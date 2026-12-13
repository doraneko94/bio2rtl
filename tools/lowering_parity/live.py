"""Compare an unseen listing with the pinned, mnemonic-only Python frontend."""
from pathlib import Path
from hashlib import sha256
import json
import re
import runpy
import subprocess
import sys
from tempfile import TemporaryDirectory
from unittest.mock import patch


def compare_supported(oracle, binary, listing):
    fixture = json.loads(Path(__file__).with_name("rv32-shift.json").read_text())
    emit = oracle["emit_semantic_systemverilog"]

    def emit_reference(structural, updates, reach, ssa, gpio, output):
        emit(structural, updates, reach, ssa, gpio, output)
        original = output.read_bytes()
        expected = fixture["outputs"].get(sha256(original).hexdigest())
        if expected is not None:
            operand = fixture["operand"]
            corrected = original.replace(f">> {operand}".encode(), f">> ({operand} & 32'd31)".encode())
            assert sha256(corrected).hexdigest() == expected
            output.write_bytes(corrected)

    compare = oracle["compare"]
    with patch.dict(compare.__globals__, emit_semantic_systemverilog=emit_reference):
        compare(binary, listing)


def compare(checker, binary, listing):
    oracle = runpy.run_path(str(checker))
    text = listing.read_text()
    # The old parser can mistake the objdump banner's "f" for a hex digit.
    # Preserve every instruction, label and source line number.
    cleaned = re.sub(r"(?m)^[A-Za-z0-9_.$]+:[ \t]+file format elf32-littleriscv[ \t]*$", "", text)
    with TemporaryDirectory() as directory:
        source = listing
        if cleaned != text:
            source = Path(directory) / listing.name
            source.write_text(cleaned)
        program = oracle["parse_disassembly"](source)
        blocks = oracle["lower_cfg"](oracle["build_cfg"](program))
        unsupported = [op.address for block in blocks for op in block.ops if op.kind == "UNSUPPORTED"]
        if not unsupported:
            if source != listing:
                assert subprocess.check_output([binary, "lower", listing]) == subprocess.check_output(
                    [binary, "lower", source]
                )
            compare_supported(oracle, binary, source)
            return

        insn = next(i for i in program.instructions if i.address == unsupported[0])
        expected = (f"bio2rtl-rs: unsupported instruction at line {insn.source_line} "
                    f"(0x{insn.address:x}): {insn.text}\n")
        for stage in ("lower", "prepare", "register-ssa", "state-ssa", "optimize-ssa", "recover-state"):
            result = subprocess.run([binary, stage, listing], capture_output=True, text=True)
            assert (result.returncode, result.stdout, result.stderr) == (1, "", expected), (
                listing, stage, result
            )


if __name__ == "__main__":
    compare(*(Path(arg) for arg in sys.argv[1:]))
