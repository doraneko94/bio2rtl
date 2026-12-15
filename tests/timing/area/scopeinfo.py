"""Check TR-1um mapping, induction and physical inventories with the selected Yosys."""
import argparse
from collections import Counter
from decimal import Decimal
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[3]


def read(path):
    return json.loads(path.read_text(), parse_float=Decimal)


def check_demo(cli, yosys, demo, listing, out):
    src = ROOT / "examples" / demo
    subprocess.run([cli, "build", src / listing, "-c", src / "project.toml", "--build-dir", out],
                   env={**os.environ, "BIO2RTL_PROOF_YOSYS": yosys}, check=True)
    mapping = out / "sampled_logic/map"
    cells = read(mapping / "technology.json")["modules"]["sampled_loop"]["cells"]
    counts = Counter(c["type"] for c in cells.values())
    areas = read(ROOT / "technology/tr1um_cell_area.json")["cell_area_um2"]
    area = sum(areas[k] * n for k, n in counts.items())
    proof = read(out / "sampled_proof.json")
    assert proof["status"] == "PASS" and proof["mapped_induction"] == "two-edge SAT"
    assert (mapping / "induction.log").read_text().count("SUCCESS!") == 2
    assert (len(cells), counts, area) == (proof["total_cells"], proof["by_type"], proof["area_um2"])

    dut = Path(listing).stem
    spice = (out / "spice" / f"{dut}_core.spice").read_text()
    assert Counter(line.split()[-1] for line in spice.splitlines() if line.startswith("X")) == counts
    assert read(out / "routed_xschem_export_audit.json")["cell_histogram"] == counts
    for path in [out / f"{dut}.structural.v", out / "xschem" / f"{dut}_core.sch", mapping / "mapped.v"]:
        assert "$scopeinfo" not in path.read_text(), path
    print(f"{dut}: {len(cells)} cells, {area} um^2")
    return mapping


def check_marker(yosys, mapping, tmp):
    # Older flatten passes do not emit this cell; exercise the real map there too.
    net = json.loads((mapping / "technology.json").read_text())
    cells = net["modules"]["sampled_loop"]["cells"]
    # A real cell with a misleading instance name still needs a library entry.
    gate = next(name for name, cell in cells.items() if cell["type"] == "MUX2")
    cells["$scopeinfo"] = cells.pop(gate)
    cells["$scopeinfo"]["type"] = "UNMAPPED_LOGIC"
    original = Counter(cell["type"] for cell in cells.values())
    cells["hierarchy_only"] = {"type": "$scopeinfo", "hide_name": 0, "parameters": {"TYPE": "module"},
                               "attributes": {}, "port_directions": {}, "connections": {}}
    (tmp / "input.json").write_text(json.dumps(net))
    shutil.copy(mapping / "map.v", tmp)
    subprocess.run([yosys, "-Q", "-q", "-p",
                    "read_json input.json; techmap -map map.v; select -assert-none t:$scopeinfo; write_json out.json"],
                   cwd=tmp, check=True)
    result = read(tmp / "out.json")["modules"]["sampled_loop"]["cells"]
    assert original == Counter(cell["type"] for cell in result.values())


def check_observable_undef(yosys, mapping, tmp):
    # Change a known-low OE pin into a free bit. Choosing zero for the golden
    # don't-care would make this incorrect implementation appear equivalent.
    for filename in ("cells.v", "observed.v", "relation.v", "induction.ys"):
        shutil.copy(mapping / filename, tmp)
    bits = read(mapping / "observed.json")["modules"]["sampled_loop"]["ports"]["proof_state"]["bits"]
    golden = (mapping / "golden.v").read_text().replace("module golden(", "module original(", 1)
    wrapper = f"""module golden(input time_ref, reset, input [31:0] gpio_sample,
        output [31:0] data, oe, output [{len(bits)-1}:0] proof_state);
        wire [31:0] enables;
        original reference(.time_ref(time_ref), .reset(reset), .gpio_sample(gpio_sample),
                           .data(data), .oe(enables), .proof_state(proof_state));
        assign oe = {{1'bx, enables[30:0]}};
    endmodule
    """
    (tmp / "golden.v").write_text(golden + wrapper)
    run = subprocess.run([yosys, "-Q", "-s", "induction.ys"], cwd=tmp,
                         stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    assert run.returncode != 0 and "proof did fail" in run.stdout.lower(), run.stdout[-1200:]


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("cli", type=Path)
    parser.add_argument("--yosys", default="yosys")
    args = parser.parse_args()
    yosys = shutil.which(args.yosys)
    if not yosys:
        parser.error(f"Yosys executable not found: {args.yosys}")
    yosys = str(Path(yosys).resolve())
    with tempfile.TemporaryDirectory() as directory:
        tmp = Path(directory)
        mapped = check_demo(args.cli.resolve(), yosys, "counter_capture_8bit", "counter.dis", tmp / "counter")
        check_marker(yosys, mapped, tmp)
        check_observable_undef(yosys, mapped, tmp)
        check_demo(args.cli.resolve(), yosys, "serial_pdm_8bit", "serial_pdm.dis", tmp / "pdm")
