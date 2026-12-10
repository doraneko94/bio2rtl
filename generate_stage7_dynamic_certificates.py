"""Compatibility entry point for the native dynamic-certificates command."""
from pathlib import Path
import sys

from bio2rtl.cli import main

if __name__ == "__main__":
    root = Path(__file__).resolve().parent
    raise SystemExit(main(["dynamic-certificates", str(root / "build"), *sys.argv[1:]]))
