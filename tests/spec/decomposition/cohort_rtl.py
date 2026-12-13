"""Compare each frozen image to its C reference at the official BIO pads from host start."""
import argparse
import json
import os
from pathlib import Path
import subprocess

from freeze import HERE, digest

p = argparse.ArgumentParser()
p.add_argument("cli", type=Path)
p.add_argument("cohort", type=Path)
p.add_argument("bio_sim", type=Path)
p.add_argument("objects", type=Path)
p.add_argument("--suite",type=Path,default=HERE)
p.add_argument("--trace-failures", action="store_true", help="Replay any pad mismatch with a passive PC and wait trace")
args = p.parse_args()
suite=args.suite.resolve()
root = HERE.parents[2]
dest = args.cohort.resolve()
manifest = json.loads((suite / "manifest.json").read_text())
assert digest(suite / "applications.c") == manifest["source_sha256"]
rows = {}
# Changes relative to the sample grid use coprime periods. Only external time
# enters the stimulus. Driven pads are resolved by the existing RTL tester.
stimulus = b"""const unsigned reference_mask = MASK;
unsigned external_stimulus(unsigned half) {
    unsigned x = (half / 337u + 1u) * 0x9e3779b9u;
    x ^= x >> 16; x *= 0x85ebca6bu; return x ^ (x >> 13);
}
"""
for image in manifest["inputs"]:
    number = image["id"]
    folder = dest / str(number)
    assert digest(folder / "program.bin") == image["machine_sha256"]
    assert digest(folder / "program.dis") == image["listing_sha256"]
    lib = folder / "rtl-reference.so"
    subprocess.run(["cc", "-O2", "-shared", "-fPIC", "-DHOST", f"-DAPP={number}",
                    "-include", suite / "applications.c", "-x", "c", "-", "-o", lib],
                   input=stimulus, check=True)
    subprocess.run([args.cli.resolve(), "prepare-imem", "program.dis", "--firmware", "program.bin",
                    "--core","0","--layout","full-bank","--out","imem.bin"],
                   cwd=folder, stdout=subprocess.DEVNULL, check=True)
    if number == 1:
        cmd = ["bash", root / "tests/timing/sampled_replay.sh", HERE.parent / "generality/pads.cpp",
               args.bio_sim.resolve(), args.objects.resolve(), folder, lib]
    else:
        cmd = [dest / "1/replay", "imem.bin", "official.json", lib]
    run = subprocess.run(cmd, cwd=folder, capture_output=True, text=True)
    (folder / "rtl-host.log").write_text(run.stdout + run.stderr)
    if run.returncode:
        diagnostics = run.stderr.splitlines()
        problem = next((line for line in diagnostics if line.startswith(
            ("pin mismatch at half-clock", "missed Quantum at tick", "unexpected state before first sampled publication"))), None)
        if not problem:
            raise RuntimeError(f"Unclassified harness failure on image {number}: {run.stderr}")
        if args.trace_failures:
            traced = subprocess.run([dest / "1/replay", "imem.bin", "official.json", lib],
                                    cwd=folder, capture_output=True, text=True,
                                    env={**os.environ, "BIO_WAIT_TRACE": str(folder / "first-difference.csv")})
            if traced.returncode == 0 or problem not in traced.stderr.splitlines():
                raise RuntimeError(f"Image {number} did not reproduce its first difference under passive tracing")
        row = {"status":"FAIL","first_difference":problem}
        (folder/"official.json").write_text(json.dumps(row,indent=2)+"\n")
    else:
        row = json.loads((folder / "official.json").read_text())
        assert row["status"] == "PASS" and row["samples"] == 512
    rows[number] = row
    print(number, row, flush=True)
(dest / "official-results.json").write_text(json.dumps({
    "reference_rtl": "7e9c9615e1c900c7ddae1c4645a87078b217abc3",
    "sample_contract": "1 MHz host, Q=256; sampled input/output at the configured publication phase; compare data and GPIO direction.",
    "input": "32-bit digital stimulus changes every 337 half clocks independently of the implementation.",
    "reference": "C application compiled for the host", "status_by_image":rows}, indent=2)+"\n")
