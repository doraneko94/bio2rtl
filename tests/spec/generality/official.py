"""Replay the development C cohort on the pinned official Verilated BIO."""
import argparse
from pathlib import Path
from evaluate import HERE, NAMES, ROOT, run

p = argparse.ArgumentParser()
p.add_argument("cli", type=Path)
p.add_argument("practical", type=Path)
p.add_argument("bio_sim", type=Path)
p.add_argument("verilated_objects", type=Path)
args = p.parse_args()
replay = None
for case, name in enumerate(NAMES, 1):
    folder = (args.practical / name).resolve()
    lib = folder / "reference.so"
    run(["cc", "-O2", "-fPIC", "-shared", "-DHOST", f"-DCASE={case}",
         "-include", HERE/"programs.c", "-x", "c", "-", "-o", lib], folder,
        input=b"const unsigned reference_mask = MASK;\n")
    run([args.cli.resolve(), "prepare-imem", "program.dis", "--firmware", "program.bin",
         "--core", "0", "--layout", "full-bank", "--out", "imem.bin"], folder)
    if replay is None:
        run(["bash", ROOT/"tests/timing/sampled_replay.sh", HERE/"pads.cpp",
             args.bio_sim.resolve(), args.verilated_objects.resolve(), folder, lib], folder)
        replay = folder / "replay"
    else:
        with (folder/"official.log").open("w") as log:
            run(["/usr/bin/time", "-f", "%e %M %x", "-o", "official.tsv",
                 replay, "imem.bin", "official.json", lib], folder, stdout=log)
