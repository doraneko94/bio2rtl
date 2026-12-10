"""Base and induction for reported modular relations on the unsliced BIO transfer."""
import argparse
import json
from pathlib import Path
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "decomposition"))
from prove_words import module


def check(folder, yosys):
    report = folder / "report.json"
    transfer = json.loads(report.read_bytes())["functions"]["evidence"]["word_transfer"]
    pairs = transfer["modular_state_relations"]
    if not pairs:
        return 0
    checks = []
    for pair in pairs:
        a, b, d = (pair[k] for k in ("left", "right", "difference_mod_2_32"))
        assert (transfer["initial"][a] - transfer["initial"][b]) % 2**32 == d
        def relation(bus):
            return f"({bus}[{32*a}+:32] - {bus}[{32*b}+:32] == 32'd{d})"
        checks.append(f"(!{relation('s')} || {relation('q')})")
    text = module(report, "original") + "\n"
    text += "module m(input [639:0] s, output ok); wire [607:0] q; original step(s,q);\n"
    (folder / "relations.v").write_text(text + "assign ok = " + " && ".join(checks) + "; endmodule\n")
    run = subprocess.run([yosys, "-p", "read_verilog relations.v; prep -top m -flatten; "
                          "check -assert; sat -timeout 40 -prove ok 1 -verify"],
                         cwd=folder, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    (folder / "relations.log").write_bytes(run.stdout)
    assert run.returncode == 0 and b"no model found: SUCCESS" in run.stdout
    return len(checks)


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("yosys", type=Path)
    p.add_argument("folders", type=Path, nargs="+")
    args = p.parse_args()
    for path in args.folders:
        print(path, check(path, args.yosys.resolve()), flush=True)
