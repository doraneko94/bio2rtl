"""Qualify archived images, pricing, report parity and sample wiring without hardware."""
import ctypes
import hashlib
import html
import json
from pathlib import Path
import random
import subprocess
import sys
import tempfile
from bench import INPUT_BITS, OUTPUT_BITS, Reference, decode, verify

out = Path(sys.argv[1]).resolve()
results = {"services":{}, "packages":[], "host_wiring":{}, "measured_on_boards":"NOT_TESTED"}
for case in ("hold","hold6","pulse","serial","vote","parallel","pwm","meter","tally"):
    folder = out/case
    text = (folder/"report.json").read_text()
    assert html.escape(text,quote=False).replace('"',"&quot;") in (folder/"report.html").read_text()
    r = json.loads(text)
    services = r["allocation"]["linked_services"]
    rows = r["allocation"]["prototype_choices"]
    if case == "parallel":
        first_table = (folder/"report.html").read_text().split("Prototype selection</h3>",1)[1].split("</table>",1)[0]
        assert "shared-clock register packages" in first_table and "PWM strobe, PIO and external logic" in first_table
    if case == "meter":
        assert r["clock"]["bio_clock_hz"] == 1000000
        first = rows[0]
        assert first["devices"] == {"RP2040":1} and first["selection_basis"]=="Source sample throughput covered"
        freq = first["nominal_timebase_hz"]
        assert freq["numerator"] * 256 == 1_000_000 * freq["denominator"]
    row = results["services"][case] = {"machine_sha256":r["machine_sha256"]}
    for service in services:
        assert service["guaranteed_sample_hz"] is None and service["measured_sample_hz"] is None
        for key in ("elf","uf2","disassembly","symbols"):
            path = folder/service[key]["path"]
            assert hashlib.sha256(path.read_bytes()).hexdigest()==service[key]["sha256"]
        a = service["path_analysis"]
        assert a["linked_sram_dispatch"] and a["linked_stack_top"]
        row[service["board"]] = {k:service[k]["sha256"] for k in ("elf","uf2")}
        row[service["board"]]["work_instruction_slots"]=a["work_instruction_slots"]
        if service["board"]=="pico2":
            assert a["conditional"]["minimum_period_clocks"] == a["conditional"]["work_cycles_upper"]+a["conditional"]["poll_miss_cycles"]+a["conditional"]["dispatch_cycles"]+1
        if service["board"] == "pico":
            cpu = a["conditional"]
            counts = cpu["minimum_period_clocks"]
            assert counts == cpu["work_cycles_upper"]+15
            rate = service["settings"]["clock_hz"]//counts
            assert rate == cpu["maximum_estimated_sampling_hz"]
            assert any(c["method"]==service["implementation"] and c["modeled_sample_ceiling_hz"]==rate for c in rows)
            row["pico"].update(min_counts=counts, service_work_max_cycles=cpu["work_cycles_upper"], model_sample_hz=rate,
                               max_service_ns=cpu["work_and_dispatch_ns_ceiling"],source_q= r["functions"]["evidence"]["sample_contract"]["sample_period_seconds"])
    assert len(services)==2
    for c in r["allocation"]["configurations"]:
        if c.get("implementation") == "Timer-paced CPU on a single GPIO port" and case=="pwm":
            device, = c["devices"]
            quote, = c["assembly_components_price"]
            total = sum(l["units"]*l["unit_price_micros"] for l in quote["lines"])
            assert total == quote["component_subtotal_micros"] and len(quote["lines"]) == 3
            choice = next(x for x in rows if x["method"]==c["implementation"] and x["devices"]==c["devices"])
            expected = c.get("linked_port",{}).get("conditional") or c["internal_cpu_model"]
            assert choice["component_quote"]["micros"] == total
            assert choice["modeled_sample_ceiling_hz"] == expected["maximum_estimated_sampling_hz"]
            image = folder/("port-"+device)/"service.elf"
            record = dict(usd_micros=total, price_quantity=quote["purchase_quantity_per_part"], lines=quote["lines"])
            if image.exists():
                data=image.read_bytes()
                assert data[:4]==b"\x7fELF" and int.from_bytes(data[18:20], "little")=={"STM32G031K8":40,"AVR32DA28":83}[device]
                record["elf_sha256"]=hashlib.sha256(data).hexdigest()
            results.setdefault("single_port_pwm",{})[device]=record
            continue
        if not c.get("logical_scope") or not c.get("external_components"): continue
        assert not c["unassigned"]
        quote=c["assembly_components_price"]
        costs=None
        if quote:
            q=quote[0]
            assert q["purchase_quantity_per_part"]==100 and q["currency"]=="USD"
            assert q["component_subtotal_micros"]==sum(l["units"]*l["unit_price_micros"] for l in q["lines"])
            costs=q["component_subtotal_micros"]
        results["packages"].append(dict(case=case,method=c["implementation"],devices=c["devices"],usd_micros=costs))
    if case not in INPUT_BITS and case!="pwm": continue
    targets=[folder/"service-pico"]
    if case=="pwm": targets.extend(folder.glob("port-*"))
    for target in targets:
        # Native build exercises the generated input and output pin translation as
        # well as the exact retained-state kernel used by the target image.
        with tempfile.TemporaryDirectory() as tmp:
            so=Path(tmp)/"sample.so"
            code='#include "update.c"\n#include "wiring.h"\nuint32_t tick(uint32_t in){uint32_t out=output_wires(bio_output()); bio_step(input_wires(in));return out;}'
            subprocess.run(["cc","-DBIO_HOST_TEST","-O2","-shared","-fPIC","-I",str(target),"-x","c","-","-o",str(so)],input=code,text=True,check=True)
            lib=ctypes.CDLL(str(so)); lib.tick.argtypes=[ctypes.c_uint32];lib.tick.restype=ctypes.c_uint32
            ref=Reference(case)
            last=phase=0
            rng=random.Random(1951)
            points=[(0,0)]
            for i in range(2048):
                n=INPUT_BITS.get(case,4)
                x=rng.randrange(1<<n)
                if case=="tally" and i<75:
                    x = (1-i%2) if i<73 else (2 if i==73 else 0)
                observe=lib.tick(x)>>n
                if case=="pwm":
                    expected=last
                    phase=(phase+1)%16
                    last=int(phase<x)
                else:
                    expected=ref.step(x)
                    start=(i+1)*1000
                    points.extend([(start-300, x),(start, x | 1<<22),(start+80,x | observe<<n)])
                assert observe==expected,(case,target,i,x,observe,expected)
            results["host_wiring"][case+"/"+target.name]=2048
            if case!="pwm":
                points.append((points[-1][0]+200,points[-1][1]))
                raw=Path(tmp)/"raw"; sampled=Path(tmp)/"samples"
                raw.write_text("time_ns,gpio\n"+"".join(f"{t},{v}\n" for t,v in points))
                decode(case,raw,sampled,50,50)
                assert verify(case,sampled)["mismatches"]==0
                t,v=points[-2];points[-2]=(t,v^(1<<n))
                raw.write_text("time_ns,gpio\n"+"".join(f"{t},{v}\n" for t,v in points))
                decode(case,raw,sampled,50,50)
                assert verify(case,sampled)["mismatches"]==1
# Exercise the alternate board pin map with a synthetic change-only capture.
with tempfile.TemporaryDirectory() as tmp:
    d=Path(tmp)
    raw=d/"physical.csv"
    reference=Reference("hold6")
    changes=[(0,0)]
    for sample in range(48):
        t=(sample+1)*1000
        trigger=sample%2
        x=trigger | ((sample*17)%64)<<1
        result=reference.step(x)
        base=(x<<1)|(result<<8)
        changes.extend([(t-250,base),(t,base|1),(t+450,base)])
    raw.write_text("time_ns,gpio\n"+"".join(f"{t},{v}\n" for t,v in changes))
    decode("hold6",raw,d/"samples",40,80,True)
    assert verify("hold6",d/"samples")["mismatches"]==0
    changes.insert(3,(1005,changes[2][1]^4))
    raw.write_text("time_ns,gpio\n"+"".join(f"{t},{v}\n" for t,v in changes))
    try:
        decode("hold6",raw,d/"samples",40,80,True)
    except ValueError as error:
        assert "ambiguous" in str(error)
    else:
        raise AssertionError("Capture accepted a data transition inside the PIO aperture")
# Bind each instrumented image to its own listing and board, including
# the alternate pin map for PWM+PIO. A normal service ELF has another hash.
for folder in sorted((out/"bench").glob("*")):
    if not folder.is_dir(): continue
    case, board = folder.name.rsplit("-",1)
    method = "CPU marker on GP22"
    if case == "hold6-pwm": case, method = "hold6", "PWM/PIO strobe on GP0"
    if case == "packed": case, method = "serial", "Packed FIFO marker on GP22"
    firmware = folder/("service.uf2" if method.startswith("CPU") else "measure.uf2")
    if not firmware.is_file(): raise ValueError(f"Missing {firmware}")
    manifest = dict(schema="bio2spec-bench-image-v1",case=case,board=board,method=method,
                    machine_sha256=results["services"][case]["machine_sha256"], firmware=firmware.name,
                    firmware_sha256=hashlib.sha256(firmware.read_bytes()).hexdigest())
    (folder/"manifest.json").write_text(json.dumps(manifest,indent=2)+"\n")
if len(sys.argv) == 4:
    cli, listing = map(lambda name: Path(name).resolve(), sys.argv[2:])
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        sample = work/"samples.csv"
        sample.write_text("sample_ns,publish_ns,input,output\n100,150,0,0\n1100,1150,0,0\n")
        record = work/"fixture.json"
        subprocess.run([sys.executable, Path(__file__).with_name("bench.py"), "check", "hold6", sample,
                        "--manifest", out/"bench/hold6-pwm-pico/manifest.json", "--instrument", "synthetic CLI test only",
                        "--resolution-ns", "1", "--max-gap-ns", "1000", "--record", record], check=True, stdout=subprocess.DEVNULL)
        cmd = [cli, "spec", listing, "--bench-result", record, "-o", work/"analysis"]
        subprocess.run(cmd, check=True, stdout=subprocess.DEVNULL)
        r = json.loads((work/"analysis/report.json").read_bytes())
        assert r["instrumented_bench"]["record"]["status"] == "PASS"
        assert r["instrumented_bench"]["guaranteed_hz"] is None
        assert "Instrumented bench test" in (work/"analysis/report.html").read_text()
        sample.write_text(sample.read_text().replace("1150", "1151"))
        rejected = subprocess.run(cmd, capture_output=True, text=True)
        assert rejected.returncode and "does not match" in rejected.stderr
        results["synthetic_import_control"] = "Bound capture accepted; changed capture rejected"
if (out/"firmware/linked.json").exists():
    results["serial_linked"]={k:{"step":(v["bio_step_symbol"] or {}).get("instructions"),"startup_and_service":v["start_bio_sampled_symbol"]["instructions"]}
                              for k,v in json.loads((out/"firmware/linked.json").read_text()).items()}
(out/"selection-evidence.json").write_text(json.dumps(results,indent=2)+"\n")
print("Service images, purchase tiers, HTML/JSON, physical pin translation and capture-checker controls passed.")
