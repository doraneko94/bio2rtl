"""Replay the two README C builds and scope their owner observations with an installed CLI."""
import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory

ROOT = Path(__file__).resolve().parents[2]
CLI = Path(sys.argv[1]).resolve()
RECORD = json.loads((ROOT / "docs/practical/fpga-ports.json").read_bytes())
EXAMPLES = ROOT / "examples"
ABSENT = ("Hardware validation:", "Hardware measurement: NOT_TESTED",
          "Board timing and hardware NOT_TESTED", "No physical test was performed")


def exercise(work, source, name, config=None):
    listing = work / name
    listing.write_bytes(source.read_bytes())
    out = work / (str(len(list(work.iterdir()))) + "-report")
    cmd = [CLI, "spec", listing.name, "-o", out]
    if config:
        (work / "project.toml").write_text(config)
        cmd.extend(["-c", "project.toml"])
    result = subprocess.run(cmd, cwd=work, env={**os.environ, "PATH": ""},
                            capture_output=True, text=True, check=True)
    r = json.loads((out / "report.json").read_bytes())
    html = (out / "report.html").read_text()
    assert all(tag not in html + result.stdout for tag in ABSENT)
    assert "physical_test" not in r and "product_qualification" not in r
    hw = r.get("hardware_verification")
    assert bool(hw) == ("Hardware verified" in result.stdout)
    assert bool(hw) == ("id='hardware-verification'" in html)
    if hw:
        assert hw["functional_result"] == "PASS"
        assert hw["platforms"] == ["Dabao BIO", "ULX3S", "Discrete IC circuit"]
        assert hw["tested_machine_sha256"] in html
        assert ("Hardware verified for the C implementation of this demo" in html) == (
            hw["image_relationship"] == "digitally_compared_image")
    return r


with TemporaryDirectory() as tmp:
    root = Path(tmp)
    for demo, name in [("counter_capture_8bit", "counter"), ("serial_pdm_8bit", "serial_pdm")]:
        work = root / name
        work.mkdir()
        data = RECORD["demos"][demo]
        folder = EXAMPLES / demo
        sampled = (folder / "project.toml").read_text()
        source = Path(__file__).parent.resolve() / "hardware-images" / (name + ".dis")
        for filename, cfg in [(name + ".dis", None), ("copy.dis", None), ("board.dis", sampled)]:
            r = exercise(work, source, filename, cfg)
            hw = r["hardware_verification"]
            assert r["machine_sha256"] == hw["tested_machine_sha256"] == data["c"]["BIO_sha256"]
            assert hw["image_relationship"] == "observed_image" and r["bio_image_bytes"] == data["c"]["BIO_bytes"]
            assert sum(hw["configuration"]["assembled_devices"].values()) == data["low_speed_digital_comparison"]["numbered_IC_packages"]
        if name == "counter":
            # Change just the initialized input history, retaining the GPIO circuit.
            original = source.read_bytes()
            changed = original.replace(b"4689                \tli\tx13,2", b"4681                \tli\tx13,0")
            assert changed != original
            altered = root / "altered.dis"
            altered.write_bytes(changed)
            variant = exercise(work, altered, name + ".dis")
            assert variant["bio_image_bytes"] == data["c"]["BIO_bytes"]
            assert variant["machine_sha256"] != data["c"]["BIO_sha256"]
            assert "hardware_verification" not in variant
        r = exercise(work, folder / "program.dis", name + ".dis")
        assert r["machine_sha256"] == data["asm"]["BIO_sha256"]
        assert r["hardware_verification"]["tested_machine_sha256"] == data["c"]["BIO_sha256"]
        assert r["hardware_verification"]["image_relationship"] == "digitally_compared_image"
        assert "hardware_verification" not in exercise(work, source, "clock.dis", sampled.replace("500\n", "501\n"))
        assert "hardware_verification" not in exercise(work, source, "map.dis", sampled.replace("led =", "different_pad ="))
        assert "hardware_verification" not in exercise(work, EXAMPLES / "clock_divider_by4/clock_divider_by4.dis", name + ".dis")
        assert "hardware_verification" not in exercise(work, ROOT / "tests/spec/parallel.dis", "custom.dis")
print("PASS: both README C images, renames, matched and mismatched setups, assembly scopes, unrelated images")
