"""Inspect the actual linked bench service, including inlined SDK FIFO polling."""
import argparse
import hashlib
import json
import re
import subprocess
from pathlib import Path


def inspect(folder, objdump, picotool):
    board = folder.name.split("-")[0]
    metadata = subprocess.check_output([picotool, "info", "-a", "measure.uf2"], cwd=folder, text=True)
    assert re.search(r"pico_board:\s+" + re.escape(board) + r"\b", metadata)
    (folder / "uf2.log").write_text(metadata)
    autonomous = folder.name.endswith("-capture")

    def symbol_stats(symbol):
        dump = subprocess.check_output([objdump, "-d", "--no-show-raw-insn",
                                        "--disassemble=" + symbol, "measure.elf"], cwd=folder, text=True)
        (folder / ("linked-" + symbol + ".dis")).write_text(dump)
        if "<" + symbol + ">:" not in dump:
            return None
        instructions = []
        backedges = []
        for pc, op, operands in re.findall(r"^[ \t]*([0-9a-f]+):[ \t]+([a-z][.a-z0-9]*)[ \t]*([^\n]*)$", dump, re.M):
            instructions.append(op)
            if op.split(".")[0] in {"b", "beq", "bne", "bcc", "bcs", "blt", "bge", "bgt", "ble",
                                     "bhi", "bls", "bmi", "bpl", "bvc", "bvs", "bhs", "blo", "cbz", "cbnz"}:
                target = re.search(r"\b([0-9a-f]+)\s+<" + symbol + r"[+>]", operands)
                if target and int(target[1], 16) <= int(pc, 16):
                    backedges.append([pc, target[1], op])
        return {"instructions": len(instructions), "load_store_opcodes":
                sum(op.startswith(("ldr", "str", "ldm", "stm")) for op in instructions),
                "backward_branches": backedges}

    service = symbol_stats("start_bio_sampled")
    assert service is not None
    return {"bio_step_symbol": symbol_stats("bio_step"), "start_bio_sampled_symbol": service,
            "periodic_cpu_service": not autonomous, "system_wcet_cycles": None,
            "sha256": {p.name: hashlib.sha256(p.read_bytes()).hexdigest()
                       for p in [folder / "measure.uf2", folder / "measure.elf"]}}


if __name__ == "__main__":
    p = argparse.ArgumentParser()
    p.add_argument("firmware", type=Path)
    p.add_argument("--objdump", default="arm-none-eabi-objdump")
    p.add_argument("--picotool", default="picotool")
    args = p.parse_args()
    folders = sorted(f.parent for f in args.firmware.glob("*/measure.elf"))
    rows = {f.name: inspect(f, args.objdump, args.picotool) for f in folders}
    (args.firmware / "linked.json").write_text(json.dumps(rows, indent=2) + "\n")
    for name, row in rows.items():
        step = row["bio_step_symbol"]
        print(name, step["instructions"] if step else "no separate symbol", row["start_bio_sampled_symbol"]["instructions"])
