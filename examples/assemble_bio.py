"""Assemble one source, repair linked errata with bio-sim and emit a matching listing."""
import argparse
from hashlib import sha256
from pathlib import Path
import json
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tests/spec/selection"))
from quantum import assemble, module, repair

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ("source", "bio_sim", "output"):
        parser.add_argument(arg, type=Path)
    args = parser.parse_args()
    out = args.output.resolve()
    out.mkdir(parents=True, exist_ok=True)
    sw = args.bio_sim.resolve() / "sw"
    sys.path.insert(0, str(sw))
    from bio_errata_check import scan_linked_code

    code = assemble(out, args.source.read_text())
    issues = scan_linked_code(code, len(code))
    if issues:
        code = repair(out, out/"code.bin", issues, module("patcher", sw/"clang2rustasm.py"))
    remaining = scan_linked_code(code, len(code))
    if remaining:
        raise ValueError(remaining)
    (out/"program.bin").write_bytes(code)
    print(json.dumps(dict(bytes=len(code), sha256=sha256(code).hexdigest(),
                          repaired=len(issues), linked_errors=remaining)))

if __name__ == "__main__":
    main()
