"""Compatibility entry point for the native compile-workspace command."""
from pathlib import Path

from bio2rtl.cli import main

if __name__ == "__main__":
    root = Path(__file__).resolve().parent
    raise SystemExit(main(["compile-workspace", str(root)]))
