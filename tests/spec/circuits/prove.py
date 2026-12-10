"""One-step induction between the original word transfer and the reconnected RTL.

The reference emits the *unsliced* original transfer. Forgotten state in the
implementation is independently arbitrary. The sample input is shared.
"""
import argparse
import json
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "decomposition"))
from prove_words import module


def miter(report):
    data = json.loads(report.read_text())
    graph = data["functions"]["circuits"]
    transfer = data["functions"]["evidence"]["word_transfer"]
    tests, member, closed, retained = [], [], [], 0
    for s in graph["storage"]:
        i, mask = s["word"], s["retained_mask"]
        retained |= mask << (32*i)
        tests.append(f"(((cut[{32*i}+:32]^gold[{32*i}+:32]) & 32'h{mask:08x})==0)")
    for i, b in enumerate(transfer["invariant"][:19]):
        constant = (~(b["possible"] ^ b["ones"])) & 0xffffffff
        if not constant:
            continue
        assert transfer["initial"][i] & constant == b["ones"]
        def test(bus):
            return f"(({bus}[{32*i}+:32] & 32'h{constant:08x})==32'h{b['ones']:08x})"
        member.append(test("s"))
        closed.append(test("gold"))
    return module(report, "original") + f"""
module m(input [639:0] s, input [607:0] forgotten, output ok);
wire [607:0] gold,cut;
localparam [607:0] keep=608'h{retained:x};
original reference(s,gold);
bio_cut_step impl({{s[639:608],(s[607:0]&keep)|(forgotten&~keep)}},cut);
assign ok=!({' && '.join(member) or '1'}) || ({' && '.join(closed+tests)});
endmodule
"""


def prove(folder, yosys):
    report = folder / "report.json"
    (folder / "cut-miter.v").write_text(miter(report))
    with (folder / "cut-proof.log").open("w") as log:
        subprocess.run([yosys, "-p", "read_verilog -sv sampled-circuits.sv cut-miter.v; "
                        "prep -top m -flatten; techmap; opt -full; sat -timeout 120 -prove ok 1 -verify"],
                       cwd=folder, stdout=log, stderr=subprocess.STDOUT, check=True)

if __name__ == "__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("yosys",type=Path)
    parser.add_argument("folders",type=Path,nargs="+")
    args=parser.parse_args()
    for directory in args.folders:
        prove(directory,args.yosys.resolve())
        print(directory, "PASS",flush=True)
