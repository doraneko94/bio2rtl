"""Assemble the frozen BIO inputs, run the upstream workaround and inspect linked .text."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import sys

from reference import WIDTH, outputs, stimulus

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / 'selection'))
from quantum import assemble, module, repair

def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("bio_sim", type=Path)
    p.add_argument("out", type=Path)
    args = p.parse_args()
    sw = args.bio_sim.resolve() / "sw"
    sys.path.insert(0, str(sw))
    from bio_errata_check import scan_linked_code
    patcher = module("patcher", sw / "clang2rustasm.py")
    manifest = {}
    digest = lambda b: hashlib.sha256(b).hexdigest()
    for name in WIDTH:
        folder = args.out.resolve() / name
        folder.mkdir(parents=True, exist_ok=True)
        code = assemble(folder, (HERE / (name + ".S")).read_text())
        findings = scan_linked_code(code, len(code))
        if findings:
            code = repair(folder, folder / 'code.bin', findings, patcher)
        remaining = scan_linked_code(code, len(code))
        if remaining or len(code) > 4096:
            raise ValueError((name, len(code), remaining))
        manifest[name] = dict(bytes=len(code), sha256=digest(code), linked_findings=remaining,
                              rewritten=len(findings), samples=len(stimulus()),
                              expected_sha256=digest(b''.join(x.to_bytes(2, 'little') for x in outputs(name))))
    result = dict(upstream=subprocess.check_output(["git", "-C", sw, "rev-parse", "HEAD"], text=True).strip(),
                  cases=manifest)
    (args.out / 'manifest.json').write_text(json.dumps(result, indent=2) + '\n')

if __name__ == '__main__':
    main()
