"""Check emitted-RTL mutations against the independent scheduler and official pin history."""
import json
import os
from pathlib import Path
import re
import subprocess
import sys

root, out, yosys = map(Path, sys.argv[1:])
root, out, yosys = root.resolve(), out.resolve(), yosys.resolve()
here = Path(__file__).resolve().parent
first = "paired_flags"
pair = "two_epochs"
reply = "open_reply"
tick = "wire tick=elapsed && phase==2;"
faults = {
    "merged_acquisitions": (pair, ".x5(x5)", ".x5(sync2 & 1)"),
    "second_read_omitted": (pair, ".gpio_sample(sync2)", ".gpio_sample(sync2 & 1)"),
    "acquisitions_swapped": (pair, ".gpio_sample(sync2)", ".gpio_sample({sync2[31:2],sync2[0],sync2[1]})"),
    "early_data_edge": (first, "if(tick) begin published<=pad_data",
                        "if(elapsed && phase==1) published<=pad_data; if(tick) begin published<=pad_data"),
    "early_oe_edge": (reply, "else if(tick) published_oe", "else if(elapsed && phase==1) published_oe"),
    "released_pad_drives_high": (reply, "assign data=published & 32'h00010000; assign oe=reset ? 32'b0 : published_oe;",
                                "assign data=reset ? 32'b0 : ~published_oe & 32'h00010000; assign oe=reset ? 32'b0 : 32'h00010000;"),
    "update_while_waiting": (reply, ".gpio_sample(sync2)", ".gpio_sample(sync2 | 2)"),
    "ignore_branch": ("serial_parity", ".x7(x7)", ".x7(32'b0)"),
    "miss_release": (first, tick, "reg alternate; always @(posedge time_ref or posedge reset) if(reset) alternate<=0; else if(wrap) alternate<=~alternate; wire tick=alternate && elapsed && phase==2;"),
    "drive_during_initialization": (first, "published_oe<=32'h00000000;", "published_oe<=32'h00010000;"),
}
results = {}
for fault, (program, before, after) in faults.items():
    deployment = root / program / "deployment"
    replay = root / program / "replay"
    dest = out / fault
    dest.mkdir(parents=True, exist_ok=True)
    src = (deployment / "core.sv").read_text()
    if src.count(before) != 1:
        raise ValueError((fault, "mutation site count", src.count(before)))
    (dest / "target.v").write_text(src.replace(before, after))
    (dest / "pin_reference.v").write_bytes((deployment / "timing/pin_reference.v").read_bytes())
    with (dest / "proof.log").open("w") as log:
        formal = subprocess.run([yosys, "-Q", "-s", deployment / "timing/pins.ys"], cwd=dest, stdout=log, stderr=log)
    if not formal.returncode or "proof did fail" not in (dest / "proof.log").read_text():
        raise ValueError((fault, "expected SAT counterexample"))
    iv = [os.getenv("IVERILOG", "iverilog")]
    if "IVERILOG_BASE" in os.environ:
        iv += ["-B", os.environ["IVERILOG_BASE"]]
    subprocess.run([*iv, "-g2012", "-s", "pads_tb", "-o", dest / "test", dest / "target.v",
                    here.parent / "startup/pads_tb.sv"], check=True)
    trace = json.loads((replay / "trace.json").read_text())
    sim = subprocess.run([os.getenv("VVP", "vvp"), dest / "test",
                          "+edges=" + str(replay / "trace.json.edges"), "+origin=" + str(trace["origin"]),
                          "+restart=" + str(trace["last_divider_reset"])], capture_output=True, text=True)
    diff = re.search(r"ACLK (\d+) generated DATA/OE (\w+/\w+) official (\w+/\w+)", sim.stdout)
    if not sim.returncode or not diff:
        raise ValueError((fault, "no official pin discrepancy", sim.stdout))
    if fault == "released_pad_drives_high":
        data, enable = (int(word, 16) for word in diff[2].split("/"))
        assert data & enable & (1 << 16) and not (int(diff[3].split("/")[1], 16) & (1 << 16))
    results[fault] = dict(bio=program, sat_counterexample=True, first_pin_difference_aclk=int(diff[1]),
                          generated=diff[2], official=diff[3])
    (out / "results.json").write_text(json.dumps(results, indent=2) + "\n")

# Corrupt the transfer used as the pin checker's reference. Only the independent
# official instruction/next-PC obligations can justify using that transfer.
for program, fault, assignment, replacement in [
    (pair, "stuck_epoch_selector", "next_x1", "x1"),
    (pair, "lost_inter_epoch_value", "next_x5", "32'b0"),
    (reply, "false_release_in_wait", "next_pad_oe", "32'b0"),
]:
    timing = root / program / "deployment/timing"
    proof = (timing / "composed.v").read_text()
    metadata = json.loads((root / program / "deployment/tr1um/sampled_proof.json").read_text())
    if assignment == "next_x1":
        phase = metadata["epochs"]["phase_word"]
        assignment, replacement = f"next_x{phase}", f"x{phase}"
    begin = proof.index(f'module sample_{metadata["sample_pc"]:x}(')
    end = proof.index("endmodule", begin)
    arm, count = re.subn(r"assign " + assignment + r"=n\d+;", f"assign {assignment}={replacement};", proof[begin:end])
    assert count == 1
    dest = out / fault
    dest.mkdir(parents=True, exist_ok=True)
    (dest / "composed.v").write_text(proof[:begin] + arm + proof[end:])
    with (dest / "proof.log").open("w") as log:
        formal = subprocess.run([yosys, "-Q", "-s", timing / "proof.ys"], cwd=dest, stdout=log, stderr=log)
    if not formal.returncode or "proof did fail" not in (dest / "proof.log").read_text():
        raise ValueError((fault, "expected official retirement counterexample"))
    results[fault] = dict(bio=program, official_instruction_counterexample=True)
(out / "results.json").write_text(json.dumps(results, indent=2) + "\n")
