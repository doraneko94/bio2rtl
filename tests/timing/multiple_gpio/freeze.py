"""Rebuild the four independent images and their expected post-transfer banks."""
import argparse
import hashlib
import json
from pathlib import Path
import sys

here = Path(__file__).resolve().parent
sys.path.insert(0, str(here.parents[1] / "spec/selection"))
from quantum import assemble, repair, module


def reference(name, inputs):
    state = old_clock = saved = parity = 0
    data = 0
    oe = int(name != "open_reply")
    banks = []
    for n, value in enumerate(inputs):
        a, b = value & 1, (value >> 1) & 1
        if name == "paired_flags":
            data = a ^ b
        elif name == "two_epochs":
            if n % 2:
                data = saved ^ b
            else:
                saved = a
        elif name == "serial_parity":
            if a and not old_clock:
                parity ^= b
            old_clock = a
            data = parity
        elif name == "open_reply":
            if not state and a:
                state = 1
            elif state and b:
                state = 0
            oe = state
        else:
            raise ValueError(name)
        banks.append([data, oe])
    return banks


def main(upstream, out, supplemental):
    sw = upstream.resolve() / "sw"
    sys.path.insert(0, str(sw))
    from bio_errata_check import scan_linked_code
    patcher = module("patcher", sw / "clang2rustasm.py")
    inputs = [0, 3, 2, 1, 1, 0, 3, 3, 2, 0, 2, 3, 0, 1, 0, 2] * 2
    manifest = {}
    sources = here / "feedback" if supplemental else here
    for source in sorted(sources.glob("*.S")):
        folder = out / source.stem
        folder.mkdir(parents=True, exist_ok=True)
        image = assemble(folder, source.read_text())
        issues = scan_linked_code(image, len(image))
        if issues:
            image = repair(folder, folder / "code.bin", issues, patcher)
        remaining = scan_linked_code(image, len(image))
        if remaining:
            raise ValueError(remaining)
        manifest[source.stem] = dict(bytes=len(image), sha256=hashlib.sha256(image).hexdigest(),
                                     patched=len(issues), linked_findings=remaining)
        if not supplemental:
            manifest[source.stem]["banks"] = reference(source.stem, inputs)
    if supplemental:
        (out / "linked.json").write_text(json.dumps(manifest, indent=2) + "\n")
    else:
        (out / "vectors.json").write_text(json.dumps(dict(inputs=inputs, programs=manifest), indent=2) + "\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("upstream", type=Path)
    parser.add_argument("out", type=Path)
    parser.add_argument("--supplemental", action="store_true")
    args = parser.parse_args()
    main(args.upstream, args.out, args.supplemental)
