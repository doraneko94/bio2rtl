"""Run the command blocks in a locally generated, trusted demo report, from the checkout root."""
import argparse
from html.parser import HTMLParser
import json
import os
from pathlib import Path
import subprocess


class Commands(HTMLParser):
    def __init__(self):
        super().__init__()
        self.blocks = {}
        self.active = None

    def handle_starttag(self, tag, attrs):
        if tag == "pre":
            self.active = dict(attrs).get("data-command")
            if self.active:
                assert self.active not in self.blocks
                self.blocks[self.active] = ""

    def handle_endtag(self, tag):
        if tag == "pre":
            self.active = None

    def handle_data(self, text):
        if self.active:
            self.blocks[self.active] += text


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("demo", choices=["counter_capture_8bit", "serial_pdm_8bit"])
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    demo = Path("examples") / args.demo
    cli = Path(os.environ["BIO2RTL"]).resolve()
    args.output.mkdir(parents=True, exist_ok=True)
    tmp_report = args.output / args.demo / "report"
    subprocess.run([cli, "spec", demo / ("counter.dis" if args.demo == "counter_capture_8bit" else "serial_pdm.dis"), "-o", tmp_report], check=True)
    cmd = Commands()
    cmd.feed((tmp_report / "report.html").read_text())
    sample = args.demo == "counter_capture_8bit"
    assert list(cmd.blocks) == ["setup", "sample", "fpga", "mapped", "timed"]
    assert " -c " not in cmd.blocks["sample"]
    shell = "\n".join(cmd.blocks.values())
    shell += '\nprintf "%s\\n" "$OUT" > "$RUN_PATH"\n'
    run_path = (args.output / args.demo / "output-path").resolve()
    subprocess.run(["bash", "-eu", "-o", "pipefail", "-c", shell],
                   check=True, env={**os.environ, "RUN_PATH":str(run_path)})
    out = Path(run_path.read_text().strip())
    assert (out / "mapped/bio_program.bin").read_bytes() == (demo / "program.bin").read_bytes()
    generated = (out / "fpga/core.sv").read_bytes()
    assert generated == (demo / "fpga/core.sv").read_bytes()
    assert generated.startswith((out / "sample/core.sv").read_bytes())
    timed = json.loads((out / "timed/report.json").read_bytes())
    rtl = out / "timed/core.sv"
    assert rtl.is_file()
    assert rtl.read_bytes() != generated
    recorded = json.loads((demo / "asic/time-proof.json").read_bytes())
    for key in ["levels", "cells", "area_um2", "program_sha256", "portable_rtl_sha256"]:
        assert timed[key] == recorded[key], key
    assert timed["levels"] == {"L1":"PASS", "L2":"PASS", "L3":"PASS", "L4":"UNKNOWN"}
    cfg = timed["settings"]
    assert cfg["clock_hz"] == {"source": "user", "value": 25_000_000}
    assert cfg["divider"]["value"] == (1250 if sample else 512)
    for key, value in [("quantum_sampled", True), ("sampled_divider_restart", True),
                       ("gpio_sync_bypass_mask", 0), ("tolerance_ps", 0)]:
        assert cfg[key] == {"source": "default", "value": value}
    print(json.dumps(timed["levels"],indent=2))


if __name__ == "__main__":
    main()
