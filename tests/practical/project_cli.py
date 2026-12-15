"""Exercise the public CLI in fresh directories. No SDK or EDA tools are needed."""
import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[2]
CASES = [
    ("counter_capture_8bit", "counter", [1, 2, 3], [16, 17, 18, 19, 23, 24, 26, 27]),
    ("serial_pdm_8bit", "serial_pdm", [1, 2, 3, 11, 12], [16]),
]


def exercise(cli, root):
    def run(*args, error=None):
        result = subprocess.run([cli, *args], cwd=root, capture_output=True, text=True)
        if error is None:
            assert result.returncode == 0, (args, result.stderr)
        else:
            assert result.returncode and error in result.stderr, (args, result.stderr)

    for folder, stem, inputs, outputs in CASES:
        demo = ROOT / "examples" / folder
        listing = stem + ".dis"
        assert (demo / listing).read_bytes() == (demo / "program.dis").read_bytes()
        shutil.copyfile(demo / listing, root / listing)
        run("spec", listing)
        run("deploy", listing)
        base = root / "build" / stem
        for name in ("report.json", "report.html", "architecture.svg"):
            assert (base / "spec" / name).is_file()
        dest = base / "deploy"
        assert (dest / "program.bin").read_bytes() == (demo / "program.bin").read_bytes()
        r = json.loads((dest / "report.json").read_text())
        assert r["project"] == stem and r["mode"] == "sample-equivalent"
        assert r["settings"]["clock_hz"] == {"source": "unknown", "value": None}
        assert r["settings"]["divider"]["value"] is None
        assert r["input_mask"] == sum(1 << pin for pin in inputs)
        assert r["may_drive_mask"] == sum(1 << pin for pin in outputs)
        assert [p["name"] for p in r["io"]] == [f"GPIO{i}" for i in sorted(inputs + outputs)]
        assert r["source_timing_equivalence"] == "NOT_PROVED" and r["hardware"] == "NOT_TESTED"
        for command in ("spec", "deploy"):
            artifact = base / command / "report.json"
            before = artifact.read_bytes()
            run(command, listing, error="-o")
            assert artifact.read_bytes() == before
        run("deploy", listing, "-c", demo / "timing.toml", error="--timing-evidence")

    for folder, stem, _, _ in CASES:
        demo = ROOT / "examples" / folder
        run("deploy", stem+".dis", "-c", demo / "project.toml", "-o", stem+"-clocked")
        out = root / (stem+"-clocked")
        report = json.loads((out / "report.json").read_bytes())
        assert report["portable_rtl"]["module"] == stem
        assert report["settings"]["divider"]["value"] == 500 and report["hardware"] == "NOT_TESTED"
        assert (out / "core.sv").read_bytes() == (demo / "fpga/core.sv").read_bytes()
        assert not (out / "top.sv").exists()

    renamed = root / "42 other.dis"
    shutil.copyfile(root / "counter.dis", renamed)
    (root / "project.toml").write_text('mode="timing-equivalent"\n')
    run("deploy", renamed.name)
    sample = root / "build/counter/deploy/core.sv"
    assert (root / "build/p_42_other/deploy/core.sv").read_bytes() == sample.read_bytes()
    # The standalone design contains the identical listing-only transfer.
    assert (ROOT / "examples/counter_capture_8bit/fpga/core.sv").read_bytes().startswith(sample.read_bytes())
    run("deploy", renamed.name, "-o", "board", "--board", "ulx3s-85", error="clock_hz")
    run("deploy", renamed.name, "-c", "absent.toml", error="absent.toml")
    run("spec", renamed.name, "-c", "absent.toml", error="absent.toml")
    config = root / "bio2rtl.toml"
    for content, expected in [
        ('divider=0', 'divider'), ('divider=65536', 'divider'), ('divider=3.5', 'divider'),
        ('clock_hz=0', 'clock_hz'), ('clock_hz=-1', 'clock_hz'),
        ('[pins]\nGPIO1="GPIO2"', 'duplicate'), ('[pins]\nGPIO0="BAD"', 'GPIO0'),
        ('mode="timing-equivalent"', 'clock_hz'),
    ]:
        config.write_text(content)
        run("deploy", renamed.name, error=expected)
    config.write_text('name="my_counter"\n[pins]\nGPIO1="COUNT"\n')
    run("spec", renamed.name)
    run("deploy", renamed.name)
    r = json.loads((root / "build/my_counter/deploy/report.json").read_text())
    assert [(p["name"],p["bio_gpio"]) for p in r["io"][:2]] == [("COUNT", 1), ("GPIO2", 2)]
    assert "COUNT" in (root / "build/my_counter/spec/report.html").read_text()
    if os.name == "posix":
        link = root / "alias.dis"
        link.symlink_to(renamed)
        config.unlink()
        run("deploy", link)
        assert (root / "build/alias/deploy/core.sv").read_bytes() == sample.read_bytes()
    config.write_text('word_implementation="shared"\n')
    run("deploy", renamed, "-o", "shared", error="clock_hz")
    config.write_text('clock_hz=25000000\ndivider=1250\n')
    run("deploy", renamed, "-o", "board", "--board", "ulx3s-85")
    config.write_text('schema="bio2rtl-project-v1.1"\nname="legacy"\n'
                      'clock={mode="sample-equivalent",source="time_ref"}\n'
                      'timing={quantum_sampled=true,gpio_sync_bypass_mask=0,tolerance_ps=0}\n'
                      'io=[' + ','.join('{gpio=%d,name="PIN%d"}' % (i,i) for i in CASES[0][2]+CASES[0][3])+']\n')
    run("deploy", renamed)
    assert (root / "build/legacy/deploy/core.sv").read_bytes() == sample.read_bytes()
    config.write_text(config.read_text().replace('{gpio=2,name="PIN2"},', ''))
    run("deploy", renamed, "-o", "missing-control", error="absent")
    config.unlink()
    # Removing the event-clock configuration must not turn live polling into a sample core.
    shutil.copyfile(ROOT / "examples/i2c_gpio_2bit/i2c-gpio-hw.dis", root / "poll.dis")
    run("deploy", "poll.dis", error="UNSUPPORTED")
    config.write_text('name="wire_bus"\n[pins]\nGPIO17="WIRE"\n')
    run("spec", "poll.dis")
    assert "WIRE" in (root / "build/wire_bus/spec/report.html").read_text()
    config.unlink()
    src = ROOT / "tests/comprehensive/listings/open_drain_handshake.dis"
    shutil.copyfile(src, root / src.name)
    run("deploy", src.name)
    r = json.loads((root / "build" / src.stem / "deploy/report.json").read_text())
    assert r["machine_analysis"]["bidirectional_mask"] == 1 << 4
    assert r["machine_analysis"]["constant_driven_mask"] == 1 << 16

    config.write_text('clock_hz=25000000\ndivider=500\n[outputs]\nbus=4')
    run("deploy", src.name, "-o", "open-drain-board", error="dynamic OE")
    config.unlink()
    alternate = root / "bench.dis"
    shutil.copyfile(ROOT / "tests/qualification/listings/reload_timer_6bit.dis", alternate)
    valid = ('clock_hz=25000000\ndivider=37\n[inputs]\npreset=[0,1,2,3,4,5]\n'
             'tick=6\nclear=7\n[outputs]\nvalue=[21,20,19,18,17,16]\ndone=22\n')
    config.write_text(valid)
    run("deploy", alternate)
    generated = (root / "build/bench/deploy/core.sv").read_text()
    assert "module bench(" in generated and "input wire [5:0] preset" in generated
    for i, bit in enumerate(range(21, 15, -1)):
        assert f"assign value[{i}] = !bio$start & bio$data[{bit}] & bio$oe[{bit}]" in generated
    for old,new,expected in [
        ("done=22","done=23","not a decoded output"), ("done=22","done=16","duplicate GPIO"),
        ("done=22","","missing output"), ("tick=6","tick=32","outside 0..31"),
        ("tick=6","tick=22","not a decoded input"), ("clear=7","always_ff=7","reserved"),
        ("clear=7","clk=7","reserved"), ("done=22","clear=22","duplicate"),
        ("done=22","done=[]","empty GPIO bus"), ("divider=37","","clock_hz and divider"),
        ("clear=7","clear=true","sampled project"),
    ]:
        config.write_text(valid.replace(old,new))
        run("deploy", alternate, "-o", "rejected", error=expected)


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("cli", type=Path)
    args = ap.parse_args()
    with tempfile.TemporaryDirectory() as td:
        exercise(args.cli.resolve(), Path(td))
    print("PASS: both demos, renamed image, clock contracts, pin aliases, dynamic OE and output collisions")
