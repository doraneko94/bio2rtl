"""Build the sampled C examples and check their IC wiring, BIO pin traces and sampled RTL."""
import argparse
import json
from pathlib import Path
import re
from shutil import copyfile
import subprocess
import sys
from tempfile import TemporaryDirectory


def run(*args, cwd=None):
    subprocess.run(args, cwd=cwd, check=True)


def check_ic_solution(cli, listing, circuit, out):
    run(cli, "spec", listing, "-o", out)
    published = circuit / "report/report.json"
    if not published.is_file():
        published = EXAMPLES.parent / "docs/performance/reports" / circuit.name / "report.json"

    def whole_design(path):
        report = json.loads(path.read_bytes())
        whole = [row for row in report["semiconductor_selection"]["specialist_ics"]
                 if row["coverage"] == "CONDITIONAL_WHOLE"]
        if len(whole) != 1:
            raise ValueError(f"{path}: expected one complete discrete design, found {len(whole)}")
        return report["allocation"]["configurations"][whole[0]["configuration_index"]]

    actual, expected = whole_design(out / "report.json"), whole_design(published)
    if actual != expected:
        fields = sorted(k for k in actual.keys() | expected.keys()
                        if k not in actual or k not in expected or actual[k] != expected[k])
        raise ValueError(f"{listing}: {fields} differ from {published}")
    return actual["chip_count"]


def rust_image(source, output):
    # Assemble the instructions actually shipped to Xous in the bio_code_aligned! body.
    # The surrounding Rust comment contains the build timestamp.
    lines = source.read_text().splitlines()
    start = next(i for i, line in enumerate(lines) if line.startswith("bio_code_aligned!("))
    end = lines.index(");", start)
    instructions = []
    for line in lines[start + 1:end]:
        if not line.strip() or line.strip().startswith("//"):
            continue
        match = re.fullmatch(r'\s*"([^"\\]*)",?\s*(?://.*)?', line)
        if not match:
            raise ValueError(f"{source}: unexpected macro operand {line!r}")
        instructions.append(match[1])
    assembly = output / "macro.s"
    assembly.write_text(".text\n" + "\n".join(instructions) + "\n")
    run("riscv64-linux-gnu-as", "-march=rv32ic", "-mabi=ilp32", assembly, "-o", "macro.o", cwd=output)
    run("riscv64-linux-gnu-ld", "-m", "elf32lriscv", "--no-relax", "-Ttext=0",
        "-e", "0", "macro.o", "-o", "macro.elf", cwd=output)
    run("riscv64-linux-gnu-objcopy", "-O", "binary", "-j", ".text", "macro.elf", "macro.bin", cwd=output)
    return (output / "macro.bin").read_bytes()


def prove_outputs(cli, original, candidate, work, yosys, abc):
    for name, listing in (("reference", original), ("candidate", candidate)):
        run(cli, "deploy", listing, "-o", work / name)

    prove_cores(work, yosys, abc)


def prove_cores(work, yosys, abc):
    # Flatten each core separately: the old and new internal register numbers may differ.
    script = []
    for name in ("reference", "candidate"):
        script.extend([f"read_verilog -sv {name}/core.sv", "hierarchy -top bio_sampled",
                       "proc", "flatten", f"rename bio_sampled {name}"])
        if name == "reference":
            script.append("design -stash original")
    copyfile(Path(__file__).with_name("sampled_outputs_miter.v"), work / "compare.v")
    script += ["design -copy-from original reference", "read_verilog compare.v",
               "synth -top compare -flatten -noabc"]
    # Older Yosys emits ordinary DFFs directly. Recent versions extract clock enables.
    if "No such command" not in subprocess.check_output(
            [yosys, "-Q", "-p", "help dffunmap"], text=True):
        script.append("dffunmap")
    script += ["aigmap", "write_aiger -zinit compare.aig"]
    (work / "compare.ys").write_text("\n".join(script) + "\n")
    run(yosys, "-Q", "-q", "-s", "compare.ys", cwd=work)
    result = subprocess.check_output(
        [abc, "-c", "read_aiger compare.aig; strash; dc2; scorr; dc2; pdr -T 60"],
        cwd=work, text=True, timeout=120)
    (work / "proof.log").write_text(result)
    if "Property proved." not in result:
        raise ValueError(f"{work}: sampled DATA/OE equivalence was not proved\n{result}")


def check(args, circuit, sw, work):
    name = circuit.name
    module = sw / name
    module.mkdir()
    copyfile(circuit / "bio_sim/main.c", module / "main.c")
    run(sys.executable, "-m", "ziglang", "build", f"-Dmodule={name}", cwd=sw)
    binary = module / f"{name}.bin"
    listing = module / f"{name}.dis"
    chip_count = check_ic_solution(args.cli, listing, circuit, work / "spec")
    if rust_image(module / f"{name}.rs", module) != binary.read_bytes():
        raise ValueError(f"{name}: the Rust macro and linked binary differ")

    run(args.cli, "prepare-imem", listing, "--firmware", binary, "--core", "0",
        "--out", work / "core0.imem")
    vectors = next(path for path in (circuit / "vectors.json", circuit / "sequence.csv")
                   if path.is_file())
    originals = [circuit / "program.bin", *circuit.glob("alternative.bin")]
    for image in [*originals, binary]:
        run(sys.executable, EXAMPLES / "simulate_demo.py", image, vectors, args.simulator,
            work / image.stem, "--divider", "500", "--quantum-hz", "50000")
    prove_outputs(args.cli, originals[0].with_suffix(".dis"), listing, work, args.yosys, args.abc)
    print(f"{name}: {originals[0].stat().st_size} B assembly, {binary.stat().st_size} B C; "
          f"{chip_count}-IC configuration matched, DATA/OE matched in bio-sim "
          "and sampled RTL equivalence proved", flush=True)


EXAMPLES = Path(__file__).resolve().parents[2] / "examples"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("bio_sim", type=Path, help="pinned, built baochip/bio-sim checkout")
    parser.add_argument("cli", type=Path, help="bio2rtl executable")
    parser.add_argument("--yosys", default="yosys")
    parser.add_argument("--abc", default="berkeley-abc")
    args = parser.parse_args()
    args.cli = args.cli.resolve()
    args.simulator = (args.bio_sim / "build/bio_sim").resolve()
    with TemporaryDirectory() as tmp:
        work = Path(tmp)
        # Do not reuse generated files or change the user's bio-sim checkout.
        archive = work / "sources.tar"
        run("git", "-C", args.bio_sim, "archive", "-o", archive, "HEAD", "sw")
        run("tar", "-xf", archive, "-C", work)
        for primary in sorted(EXAMPLES.rglob("program.S")):
            output = work / primary.parent.name
            output.mkdir()
            check(args, primary.parent, work / "sw", output)


if __name__ == "__main__":
    main()
