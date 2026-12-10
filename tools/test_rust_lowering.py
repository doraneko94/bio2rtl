"""Compatibility entry point for the Rust frontend lowering regression."""
import os
from pathlib import Path
import sys

if __name__ == "__main__":
    manifest = Path(__file__).resolve().parents[1] / "Cargo.toml"
    os.execvp("cargo", ["cargo", "run", "--quiet", "--locked", "--manifest-path", str(manifest),
                        "--example", "compare-lowering", "--", "--python",
                        sys.executable, *sys.argv[1:]])
