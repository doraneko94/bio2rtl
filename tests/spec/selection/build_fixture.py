"""Build a new test listing with the official assembly rewrite and final linked-code scan."""
import argparse
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile


def generate(upstream, module, listing):
    sw = upstream.resolve() / "sw"
    name = module.name
    if not re.fullmatch(r"[A-Za-z][A-Za-z0-9_]*", name) or not (module / "main.c").is_file():
        raise ValueError("Expected a C module directory with main.c and an identifier as its name")
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        for script in ("build.zig", "bio_errata_check.py", "clang2rustasm.py", "map_regs.py"):
            shutil.copyfile(sw / script, work / script)
        shutil.copytree(sw / "include", work / "include")
        shutil.copytree(module, work / name, ignore=shutil.ignore_patterns("*.dis", "*.bin", "*.rs", "*.o"))
        zig = [shutil.which("zig")] if shutil.which("zig") else [sys.executable, "-m", "ziglang"]
        subprocess.run([*zig, "build", f"-Dmodule={name}", "-Demit-listing=true"], cwd=work, check=True)
        # The official binary path runs the linked executable-extent check. Require both
        # fresh outputs; a skipped listing (e.g. missing objdump) cannot qualify an input.
        if not (work / name / f"{name}.bin").stat().st_size:
            raise ValueError("Empty linked BIO")
        listing.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(work / name / f"{name}.dis", listing)


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    for key in ("upstream", "module", "listing"):
        p.add_argument(key, type=Path)
    args = p.parse_args()
    generate(args.upstream, args.module, args.listing)
