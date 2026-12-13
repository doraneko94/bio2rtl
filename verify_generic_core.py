"""Compatibility entry point for the native verify-core command."""
from pathlib import Path

from bio2rtl.cli import main

if __name__ == "__main__":
    root = Path(__file__).resolve().parent
    raise SystemExit(main(["verify-core", str(root)]))
