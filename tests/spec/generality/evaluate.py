"""Compile C independently for RV32I and the native differential reference."""
import argparse
import ctypes
import json
import os
from pathlib import Path
import random
import re
import shutil
import subprocess

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
NAMES = ["frequency", "pulse_width", "encoder", "variable_duty", "complementary",
         "trigger", "spi_rx", "encoder_pwm", "frequency_serial", "pwm_width"]
REGS = "".join(f"+reserve_x{i}" for i in range(16, 32))

def run(cmd, cwd, **kwargs):
    return subprocess.run(cmd, cwd=cwd, check=True, **kwargs)

def compile_bio(source, folder, flags):
    zig = os.environ.get("ZIG") or shutil.which("zig") or "python-zig"
    run([zig,"cc","-target","riscv32-freestanding","-mcpu=generic_rv32"+REGS,
         "-Os","-ffreestanding","-fno-stack-protector","-fno-jump-tables","-g0",
         *flags,"-c",source,"-o","program.o"],folder)
    # The BIO starts at address zero regardless of the ELF entry word.
    (folder/"link.ld").write_text("ENTRY(_start) SECTIONS { . = 0; .text : { *(.text._start) *(.text .text.*) } }\n")
    run(["riscv64-linux-gnu-ld","-m","elf32lriscv","--no-relax","-T","link.ld","-e","_start",
         "program.o","-o","program.elf"],folder)
    with (folder/"program.dis").open("w") as f:
        run(["riscv64-linux-gnu-objdump","-d","-M","numeric,no-aliases","program.elf"],folder,stdout=f)
    assert re.search(r"^00000000 <_start>:",(folder/"program.dis").read_text(),re.M)
    run(["riscv64-linux-gnu-objcopy","-O","binary","-j",".text","program.elf","program.bin"],folder)

def analyze(cli, folder):
    with (folder/"spec.log").open("w") as log:
        run(["/usr/bin/time","-f","%e %M","-o","cost.tsv",cli,"spec","--emit-models","program.dis","-o","analysis"],folder,stdout=log,stderr=log)
    r=json.loads((folder/"analysis/report.json").read_text())
    time,rss=(folder/"cost.tsv").read_text().split()
    alloc=r["allocation"]
    options=alloc["configurations"]
    cpu=next((c for c in options if c.get("implementation","").startswith("CPU sampled") and c["devices"]=={"RP2040":1}),None)
    return r, cpu, {"bytes":(folder/"program.bin").stat().st_size,"instructions":len(re.findall(r"^\s*[a-f0-9]+:\s+[a-f0-9]+\s", (folder/"program.dis").read_text(),re.M)),"cores":1,
        "features":[f["kind"] for f in r["functions"]["features"].values()],
        "residual":r["functions"]["residual"],"conditional":[c["devices"] for c in options if c["status"]=="CONDITIONAL MATCH"],
        "sampled_cpu":bool(cpu),"nodes":alloc["search_nodes"],"truncated":alloc["truncated"],
        "seconds":float(time),"peak_rss_KiB":int(rss),"physical":"NOT_TESTED"}

def differential(source,folder,flags,cpu):
    code=folder/"analysis"/cpu["pico_sdk_startup_c"]
    run(["cc","-std=c11","-O2","-shared","-fPIC","-DHOST","-DBIO_HOST_TEST",*flags,source,code,"-o","compare.so"],folder)
    lib=ctypes.CDLL(str(folder/"compare.so"))
    lib.reference_step.argtypes=[ctypes.c_uint32]
    lib.reference_step.restype=lib.bio_output.restype=ctypes.c_uint32
    lib.bio_step.argtypes=[ctypes.c_uint32]
    rng=random.Random(1607)
    seq=[0]*64+[1]*301+[0,2,4,6]+[v for _ in range(2) for v in range(256)]+[rng.getrandbits(32) for _ in range(8192)]
    previous=0
    for tick,v in enumerate(seq):
        assert lib.bio_output()==previous,(tick,v,previous,lib.bio_output())
        previous=lib.reference_step(v)
        lib.bio_step(v)
    assert lib.bio_output()==previous
    return len(seq)

def sdk_headers(folder):
    stub=folder/"mock-sdk"
    for header in ("pico/stdlib.h","hardware/pwm.h","hardware/clocks.h"):
        include=stub/header
        include.parent.mkdir(parents=True,exist_ok=True)
        include.write_text("/* API provided by the register-model harness. */\n")
    return stub

def check_cpu_pins(folder, cpu, flags):
    routes=cpu["assignments"][0]["gpio_bio_to_pico"]
    assert len(set(routes.values()))==len(routes) and all(p<30 for p in routes.values())
    pairs=", ".join(f"{{{int(bio)}, {pad}}}" for bio,pad in routes.items())
    (folder/"pins.h").write_text("static const uint routes[][2] = {"+pairs+"};\n")
    generated=folder/"analysis"/cpu["pico_sdk_startup_c"]
    run(["cc","-std=c11","-O2","-I",folder,"-I",sdk_headers(folder),*flags,
         f'-DMODELED_CLK_SYS={cpu["timing"]["clk_sys_hz"]}u',
         f'-DGENERATED_C="{generated}"',HERE/"cpu_startup.c","-o","check-cpu-pins"],folder)
    run(["./check-cpu-pins"],folder)

def main():
    ap=argparse.ArgumentParser()
    ap.add_argument("binary",type=Path)
    ap.add_argument("output",type=Path)
    args=ap.parse_args()
    out=args.output.resolve()
    rows={}
    for i,name in enumerate(NAMES,1):
        folder=out/name
        folder.mkdir(exist_ok=True,parents=True)
        flags=[f"-DCASE={i}"]
        compile_bio(HERE/"programs.c",folder,flags)
        r,cpu,row=analyze(args.binary.resolve(),folder)
        assert cpu is not None, (name, row)
        row["native_sample_checks"]=differential(HERE/"programs.c",folder,flags,cpu)
        check_cpu_pins(folder,cpu,flags)
        row["modeled_cpu_pin_publications"]=4097
        required={"frequency":"data_hold","pulse_width":"pulse_width","encoder":"quadrature_counter",
                  "variable_duty":"configured_pwm","complementary":"pwm","trigger":"count_triggered_pulse"}
        if name in required:
            assert required[name] in row["features"], (name,row)
        if name=="variable_duty":
            feature=next(iter(r["functions"]["features"].values()))
            assert feature["evidence"]["setting_range"]==[0,15]
        if name=="trigger":
            assert any("RP2040" in d for d in row["conditional"])
            assert next(iter(r["functions"]["features"].values()))["evidence"]["threshold"]==5
        if name=="complementary":
            hardware = next(c for c in r["allocation"]["configurations"] if c.get("implementation")=="Synchronized hardware PWM slices" and c["devices"]=={"RP2040":1})
            assert hardware["status"]=="CONDITIONAL MATCH" and not hardware["unassigned"]
            assert len(hardware["timers"])==2 and hardware["cpu_interventions_after_start"]==0
            assert (folder/"analysis"/hardware["pico_sdk_startup_c"]).is_file()
            # Compile the emitted SDK startup against a register recorder and
            # check the complete digital PWM wave, including times between samples.
            generated=folder/"analysis"/hardware["pico_sdk_startup_c"]
            clock=hardware["timing"]["clk_sys_hz"]
            assert clock == hardware["timing"]["pwm_divider"] * 1_000_000
            run(["cc","-std=c11","-Wall","-Werror","-O2","-I",sdk_headers(folder),
                 f'-DMODELED_CLK_SYS={clock}u',
                 f'-DGENERATED_C="{generated}"',HERE/"pwm_startup.c","-o","check-pwm"],folder)
            for k in [1,3,hardware["timing"]["ticks_per_sample_range"][1]]:
                run(["./check-pwm",str(k)],folder)
        rows[name]=row
        print(name,row["features"],row["residual"],row.get("native_sample_checks",0),flush=True)
        (out/"evaluation.json").write_text(json.dumps(rows,indent=2)+"\n")
if __name__=="__main__":
    main()
