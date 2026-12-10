"""Package the reports selected by the completed suites. Never bundle tool binaries."""
import argparse
import hashlib
import html
import io
import json
from pathlib import Path
import re
import tarfile
import zipfile

parser = argparse.ArgumentParser()
parser.add_argument("output", type=Path)
parser.add_argument("baseline", type=Path)
args = parser.parse_args()
out = args.output.resolve()
baseline = args.baseline.resolve()
baseline.mkdir(parents=True, exist_ok=True)
repository = Path(__file__).resolve().parents[3]
references = repository / "docs/baseline"
paths = set()

def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()

def read(path):
    return json.loads(path.read_text())

def clean(data):
    # Some compiler diagnostics include the workspace; keep the relative evidence path.
    return data.replace((str(out) + "/").encode(), b"build/spec-generality/").replace(
        (str(repository) + "/").encode(), b"").replace(str(repository).encode(), b".").replace(
        (str(Path.home()) + "/").encode(), b"~/")

def select(directory, *names):
    for name in names:
        path = directory / name
        if not path.is_file():
            raise FileNotFoundError(path)
        paths.add(path)

def reports(folder, machine=None):
    select(folder, "report.json", "report.html")
    if machine:
        select(machine.parent, machine.name)
    r = read(folder / "report.json")
    if machine and machine.with_suffix(".bin").is_file():
        assert r["machine_sha256"]==digest(machine.with_suffix(".bin")), machine
    if "architecture" in r:
        import sys
        sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
        from report_parity import check
        check(folder)
        select(folder, "architecture.svg")
    else:
        page=(folder/"report.html").read_text()
        marker="<summary>Full analysis and evidence</summary><pre>"
        assert marker in page, folder
        embedded=page.rsplit(marker,1)[1].split("</pre>",1)[0]
        assert json.loads(html.unescape(embedded))==r, folder
    for c in r["allocation"]["configurations"]:
        if c.get("pico_sdk_startup_c"):
            select(folder, c["pico_sdk_startup_c"])
        for a in c["assignments"]:
            if isinstance(a.get("program"), str):
                name = "pio-" + hashlib.sha256(a["program"].encode()).hexdigest() + ".pio"
                select(folder, name)
                if (folder / (name + ".json")).is_file():
                    select(folder, name + ".json")
    return r["machine_sha256"]

def suite(directory, name):
    select(directory, name)
    return read(directory / name)

def rust_tests(path):
    select(path.parent, path.name)
    totals = re.findall(r"test result: ok\. (\d+) passed; (\d+) failed; (\d+) ignored", path.read_text())
    assert totals and "test result: FAILED" not in path.read_text()
    return dict(zip(("passed", "failed", "ignored"), map(sum, zip(*(map(int,t) for t in totals)))))

index = {"comparison_commit":"da7f54defc349aed6ca3cf5c0b7fb8a1c2836747",
         "recognition_freeze":"2b3b06a", "implementation":"3d18f87768f1d41f3946783969712c2e985432f5",
         "sample_and_pin_verification":"168e0e4",
         "rust":{"before":rust_tests(out/"baseline-tests.log"), "after":rust_tests(out/"accepted-tests.log")},
         "discrete_search":suite(out,"benchmark.json"),
         "same_machine_comparison":suite(out/"before","comparison.json")}
index["optimization_and_symbols"]=suite(out/"optimizations","results.json")
for case, row in index["optimization_and_symbols"].items():
    folder=out/"optimizations"/case
    row["machine_sha256"]=reports(folder/"analysis",folder/"program.dis")
    select(folder,"unrelated.dis")
for cohort, name in [("practical","evaluation.json"), ("holdout","holdout.json"), ("scale","scale.json")]:
    directory = out/cohort
    rows = suite(directory, name)
    for key, case in rows.items():
        folder = directory.joinpath(*key.split("-")) if cohort=="scale" else directory/key
        report = folder/"analysis"
        case["report"] = str((report/"report.html").relative_to(out))
        case["machine_sha256"] = reports(report,folder/"program.dis")
        if cohort=="practical":
            select(folder, "official.json", "program.bin")
            assert (folder/"imem.bin").read_bytes().startswith((folder/"program.bin").read_bytes())
            replay=read(folder/"official.json")
            assert replay["status"]=="PASS" and replay["output_changes"]>0 and replay["samples"]==512,key
            case["official_simulation"] = {**replay,"imem_sha256":digest(folder/"imem.bin")}
    index[cohort] = rows
for pattern in ("variants/*/report.json","legacy/*/analysis/report.json","hosts/*/report.json","meter/report.json"):
    files = sorted(out.glob(pattern))
    assert files, pattern
    for report in files:
        folder = report.parent
        machine = None
        if pattern.startswith("variants"):
            machine = folder.with_suffix(".dis")
        if pattern.startswith("legacy"):
            machine = folder.parent/"anonymous.dis"
        reports(folder,machine)
index["compiled_expander"] = {}
for mode, directory in [("RV32I",out/"expander-c"), ("BIO toolchain",out/"expander-c/toolchain/target_io")]:
    row = suite(directory,"evaluation.json")
    row["machine_sha256"] = reports(directory/"analysis",directory/"program.dis")
    row["report"] = str((directory/"analysis/report.html").relative_to(out))
    index["compiled_expander"][mode] = row

index["sampled_proofs"]={}
proof_depths={"meter":None,"c-meter":None,"live-duty":17,"serial-rx":34,"encoder-duty":17,"gated-pwm":17}
for case, depth in proof_depths.items():
    folder = out/"meter-proofs"/case
    for file in folder.iterdir():
        if file.suffix in (".log",".c"):
            paths.add(file)
    assert "VERIFICATION SUCCESSFUL" in (folder/"proof.log").read_text()
    if depth is None:
        assert "VERIFICATION FAILED" in (folder/"mutation.log").read_text()
    row={"proof":str((folder/"proof.log").relative_to(out))}
    if depth is None:
        row.update(method="initialized base and universal update",wrap_mutation_rejected=True)
    else:
        row.update(method="bounded symbolic input sequence",samples=depth)
    index["sampled_proofs"][case]=row
index["wide_finite"] = {}
index["wide_mapped"] = {}
index["wide_initialized_L3"] = {}
for case in ("count32","count64","count4x8","shift32","crc32"):
    index["wide_finite"][case]=suite(out/"wide"/case,"result.json")
    index["wide_mapped"][case]=suite(out/"whole"/case/"pin-contract","result.json")
    layouts={}
    for mode in ("registered-bus-imem","registered-bus-dabao"):
        folder=out/"wide-l3"/case/mode/"joined"
        joined=suite(folder,"result.json")
        assert joined["levels"]["L3"]=="PASS" and joined["levels"]["L4"]=="UNKNOWN",case
        layouts[mode]=joined["levels"]
    index["wide_initialized_L3"][case]=layouts
index["c_alternatives"]={}
official_cases=read(references/"wide-c-official.json")["cases"]
for case, reference in read(references/"wide-c-variants.json")["cases"].items():
    folder=out/"c-variants"/case
    pins=suite(folder/"pin-contract","result.json")
    replay=suite(folder,"official.json")
    cells=read(folder/"published/circuit_specification.json")["standard_cells"]["core"]
    assert pins["status"]=="PASS" and pins["mapped_sha256"]==reference["inductive_mapped_pins"]["mapped_sha256"], case
    assert cells==reference["mapped_core"] and replay==reference["official_finite"], case
    row={"mapped_core":cells,"official_finite":replay,"inductive_mapped_pins":pins}
    index["c_alternatives"][case]=row
    layouts=official_cases[case]["per_layout"]
    row["official_L3_reruns"]={}
    for layout, mode in (("full-bank","registered-bus-imem"),("dabao-console","registered-bus-dabao")):
        if layouts[layout]["levels"]["L3"]!="PASS":
            continue
        proof=out/"c-l3"/folder.name/mode
        assert suite(proof,"official-level.json")["L3"]=="PASS", (case,layout)
        joined=suite(proof/"joined","result.json")
        row["official_L3_reruns"][layout]=joined["levels"]
index["cycle_reruns"]={}
for case, reference in read(references/"bio-cycle-gpio-order.json")["cases"].items():
    group="cycle_divider" if case=="divider" else "cycle_counter"
    folder=out/"confirmed"/group
    proof=suite(folder/case,"clocked_pad_proof.json")
    cells=read(folder/case/"circuit_specification.json")["standard_cells"]["core"]
    assert cells==reference["mapped_core"], case
    for key in ("status","verilog_sha256","reference_bridge_sha256","reference_states",
                "mapped_product_transitions","full_rtl_projection_proof"):
        assert proof[key]==reference["proof"][key], (case,key)
    direct=(folder/(case+"-direct.log")).read_text().splitlines()[-1]
    steps=reference["continuous_official_simulation"]["half_clock_steps"]
    assert direct==f"DIRECT PASS 12 {steps}",case
    select(folder,case+"-direct.log",case+"-pulses.log",case+".tsv")
    index["cycle_reruns"][case]={"mapped_core":cells,"clocked_pad_status":proof["status"],
        "full_rtl_projection_proof":proof["full_rtl_projection_proof"],"continuous_official_replay":direct}
for name in ("inverted","ignore_reset"):
    select(out/"confirmed/cycle_counter"/name,"mutation.log")
index["timed_tr1um"] = {}
for case in ("pulse_width","variable_pwm","timeout"):
    r=suite(out/"timing"/case/"published","sampled_proof.json")
    index["timed_tr1um"][case]={"cells":sum(r["by_type"].values()),"area_um2":r["area_um2"],
                                "mapped_verilog_sha256":r["mapped_verilog_sha256"]}
    layouts={}
    for mode in ("registered-bus-sampled","registered-bus-sampled-dabao"):
        folder=out/"timing"/case/mode
        joined=suite(folder/"joined","result.json")
        replay=suite(folder,"official.json")
        assert joined["levels"]["L3"]=="PASS" and replay["status"]=="PASS",case
        layouts[mode]=joined["levels"]
    index["timed_tr1um"][case]["initialized_layouts"]=layouts
index["ulx3s"]={}
for case, expected in read(references/"bio2spec-platform.json")["ulx3s"].items():
    folder=out/"fpga-final"/case
    actual={"core_sv_sha256":digest(folder/"core.sv"),"ulx3s_bit_sha256":digest(folder/"ulx3s-85/top.bit")}
    assert all(expected[key]==value for key,value in actual.items()),case
    index["ulx3s"][case]={**actual,"reproduction":"PASS","new_hardware_test":"NOT_TESTED"}
    select(folder/"ulx3s-85","stages.tsv","timing.log")
for name in ("qualification-final.log","platform-final.log","hosts-final.log","firmware.log",
             "optimization.log","cohort-comparison.log","atomic-clippy.log","practical-final.log",
             "events.log","area.log","fpga-final.log","cbmc.log","accepted-tests.log","wide-area.log"):
    select(out,name)
for name in ("bom","packages","cascade"):
    for file in (out/name).iterdir():
        if file.suffix in (".log",".json",".v",".ys"):
            paths.add(file)
index["official_baseline_composite"]=suite(out/"official-parallel","official.json")
archive=baseline/"bio2spec-generality-evidence.tar.xz"
with tarfile.open(archive, "w:xz", preset=3) as tar:
    for source in sorted(paths):
        data=clean(source.read_bytes())
        info=tarfile.TarInfo(str(source.relative_to(out)))
        info.size=len(data)
        tar.addfile(info,io.BytesIO(data))
index["reports_archive"]={"file":archive.name,"files":len(paths),"sha256":digest(archive)}
bundle=out/"pico-firmware.zip"
index["firmware"]={}
with zipfile.ZipFile(bundle, "w") as z:
    for board in ("pico","pico2"):
        for case in ("nine_workers","window","meter","trigger","encoder_pwm","complementary"):
            key=f"{board}-{case}"
            metadata=(out/"firmware"/key/"uf2-info.log").read_text()
            assert re.search(r"^\s*pico_board:\s+" + board + r"$", metadata, re.M)
            sdk=re.search(r"^\s*sdk version:\s+(\S+)", metadata,re.M).group(1)
            row={"physical":"NOT_TESTED","uf2_board":board,"sdk_version":sdk}
            for kind in ("elf","uf2"):
                file=out/"firmware"/key/("measure."+kind)
                member=zipfile.ZipInfo(str(file.relative_to(out/"firmware")))
                member.compress_type=zipfile.ZIP_DEFLATED
                z.writestr(member,file.read_bytes())
                row[kind+"_sha256"]=digest(file)
            index["firmware"][key]=row
index["firmware_bundle"]={"file":bundle.name,"sha256":digest(bundle),"scope":"local build with debug ELF files"}
index_path=baseline/"bio2spec-generality.json"
index_path.write_bytes(clean((json.dumps(index,indent=2)+"\n").encode()))
for file in (archive,index_path,bundle):
    print(file.name,file.stat().st_size,digest(file))
