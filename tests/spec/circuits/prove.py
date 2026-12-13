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


def miter(report, word=None, boundary=None, interface="", projected=False):
    data = json.loads(report.read_text())
    graph = data["functions"]["circuits"]
    transfer = data["functions"]["evidence"]["word_transfer"]
    tests, member, closed, retained = [], [], [], 0
    for s in graph["storage"]:
        i, mask = s["word"], s["retained_mask"]
        retained |= mask << (32*i)
        if word is None or word == i:
            tests.append(f"(((cut[{32*i}+:32]^gold[{32*i}+:32]) & 32'h{mask:08x})==0)")
    for i, b in enumerate(transfer["invariant"][:19]):
        constant = (~(b["possible"] ^ b["ones"])) & 0xffffffff
        if not constant:
            continue
        assert transfer["initial"][i] & constant == b["ones"]
        def test(bus):
            return f"(({bus}[{32*i}+:32] & 32'h{constant:08x})==32'h{b['ones']:08x})"
        member.append(test("s"))
        if word is None or word == i:
            closed.append(test("gold"))
    # The independent reference evaluates all 32 untruncated result bits.
    # Prove every proposed cross-word invariant on that result, including
    # histories/inputs not present in the finite test vectors.
    for relation in transfer.get("proved_width_reductions", []):
        if "history_word" not in relation:
            continue
        history, count = relation["history_word"], relation["word"]
        assert transfer["initial"][history].bit_count() == transfer["initial"][count]
        def population(bus):
            total = "32'd0 + " + " + ".join(f"{bus}[{32*history+b}]" for b in range(32))
            return f"({bus}[{32*count}+:32] == ({total}))"
        member.append(population("s"))
        closed.append(population("gold"))
    arguments = ""
    ports = ""
    if interface:
        arguments = ", " + interface
        ports = ", cuts"
    observations = closed + tests
    if boundary is not None:
        observations = ["original_cut == impl_cut", f"(original_cut & ~32'h{boundary:08x}) == 0"]
        if projected:
            observations = [f"(original_cut & 32'h{boundary:08x}) == impl_cut"]
    outputs = ", original_cut" if boundary is not None else ""
    impl_outputs = ", impl_cut" if boundary is not None else ""
    return module(report, "original") + f"""
module m(input [639:0] s, input [607:0] forgotten{arguments}, output ok);
wire [607:0] gold,cut; wire [31:0] original_cut,impl_cut;
localparam [607:0] keep=608'h{retained:x};
original reference(s,gold{ports}{outputs});
bio_cut_step impl({{s[639:608],(s[607:0]&keep)|(forgotten&~keep)}},cut{ports}{impl_outputs});
assign ok=!({' && '.join(member) or '1'}) || ({' && '.join(observations) or '1'});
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
