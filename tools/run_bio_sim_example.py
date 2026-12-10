#!/usr/bin/env python3
"""Compatibility entry point for building the bundled BIO C examples."""
import os
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from bio2rtl.cli import main as run


def main():
    os.environ.setdefault("BIO2RTL_ZIG_PYTHON", sys.executable)
    return run(["run-bio-sim-example", *sys.argv[1:]])


if __name__ == "__main__":
    raise SystemExit(main())
