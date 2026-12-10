#!/usr/bin/env python3
"""Compatibility entry point for the Rust I2C electrical benchmark generator."""
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from bio2rtl.cli import main

if __name__ == "__main__":
    raise SystemExit(main(["generate-i2c-benchmark", *sys.argv[1:]]))
