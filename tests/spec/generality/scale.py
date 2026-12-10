"""Linked, reachable, externally configured nonlinear filter stages in 4 KiB IMEM."""
from pathlib import Path
import argparse
import json
from evaluate import analyze, run


def create(folder, count, family):
    # Each stage predicates an 8-bit accumulator adjustment on a different
    # combination of the previous result and the sampled configuration word.
    # Both branch outcomes are executable and feed subsequent output.
    text=[".option norvc",".text",".globl _start","_start:","li x3,0","li x21,0","li x6,256","mv x24,x6","sample:","mv x20,zero","mv x7,x21","andi x4,x7,255"]
    for i in range(count):
        if family=="calibration":
            # Separate ADC codes select a calibrated output word. A code
            # outside the calibrated region holds the last output.
            text.extend([f"bne x4,x6,skip{i}",f"xori x3,x6,{(i*i*23+i*11+7)%16}",f"skip{i}:","addi x6,x6,1"])
        else:
            tap=1<<(i%8)
            step=1+2*((i*19+i//7)%63)
            text.extend(["xor x5,x4,x3", f"andi x5,x5,{tap}",f"beq x5,zero,skip{i}",
                         f"addi x3,x3,{step}",f"skip{i}:","srli x5,x3,1","xor x3,x5,x3","andi x3,x3,255"])
    if family=="calibration":
        text[text.index("andi x4,x7,255")]="li x6,512\naddi x6,x6,-1\nand x4,x7,x6\nli x6,0"
        # A multi-bit calibrated word is observable. Input GPIO8 stays free.
        text[text.index("li x6,256")]="lui x6, 4080"
        text.extend(["slli x5,x3,12","slli x5,x5,4","mv x21,x5","beq zero,zero,sample"])
    else:
        text.extend(["andi x5,x3,1","slli x5,x5,8","mv x21,x5","beq zero,zero,sample"])
    (folder/"program.S").write_text("\n".join(text)+"\n")
    run(["riscv64-linux-gnu-as","-march=rv32i","-mabi=ilp32","-mno-relax","program.S","-o","program.o"],folder)
    run(["riscv64-linux-gnu-ld","-m","elf32lriscv","--no-relax","-Ttext=0","-e","_start","program.o","-o","program.elf"],folder)
    with (folder/"program.dis").open("w") as f:
        run(["riscv64-linux-gnu-objdump","-d","-M","numeric,no-aliases","program.elf"],folder,stdout=f)
    run(["riscv64-linux-gnu-objcopy","-O","binary","-j",".text","program.elf","program.bin"],folder)

def main():
    ap=argparse.ArgumentParser()
    ap.add_argument("cli",type=Path)
    ap.add_argument("dest",type=Path)
    args=ap.parse_args()
    results={}
    for family in ("filter","calibration"):
      for cap in (1024,2048,3072,4096):
        folder=args.dest.resolve()/family/str(cap)
        folder.mkdir(parents=True,exist_ok=True)
        stages=(cap-44)//28 if family=="filter" else (cap-56)//12
        create(folder,stages,family)
        report,kernel,row=analyze(args.cli.resolve(),folder)
        row["word_transfer_nodes"]=len((report["functions"]["evidence"] or {}).get("word_transfer",{}).get("nodes",[]))
        if family=="filter":
            assert row['residual'] and not row['conditional'] and kernel
            import ctypes
            source=folder/"analysis"/kernel["pico_sdk_startup_c"]
            run(["cc","-shared","-fPIC","-O2","-DBIO_HOST_TEST",source,"-o","kernel.so"],folder)
            lib=ctypes.CDLL(str(folder/"kernel.so"))
            state=0
            for code in [0,255]+list(range(256))+list(reversed(range(256))):
                assert lib.bio_output()==((state & 1)<<8)
                for i in range(stages):
                    if (code^state) & (1<<(i%8)):
                        state+=1+2*((i*19+i//7)%63)
                    state=(state^(state>>1))&255
                lib.bio_step(code)
            assert lib.bio_output()==((state & 1)<<8)
            row['native_checks']=514
        else:
            assert kernel is not None and row["word_transfer_nodes"] > 0
            import ctypes
            source=folder/"analysis"/kernel["pico_sdk_startup_c"]
            run(["cc","-shared","-fPIC","-O2","-DBIO_HOST_TEST",source,"-o","kernel.so"],folder)
            lib=ctypes.CDLL(str(folder/"kernel.so"))
            previous=0
            for code in [511,0]+list(range(512))+list(reversed(range(512))):
                assert lib.bio_output()==previous
                if code<stages: previous=((code^((code*code*23+code*11+7)%16))&255)<<16
                lib.bio_step(code)
            assert lib.bio_output()==previous
            row['native_checks']=1026
        assert cap-32 < row['bytes'] <= cap
        row['stages']=stages
        results[f"{family}-{cap}"]=row
        (args.dest.resolve()/"scale.json").write_text(json.dumps(results,indent=2)+"\n")
        print(cap,row,flush=True)

if __name__=="__main__":
    main()
