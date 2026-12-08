#!/usr/bin/env python3
"""Compatibility entry point for the Rust example signal regression."""
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))
from bio2rtl.cli import main as run


def main():
    args = sys.argv[1:]
    for flag, directory in [("--build-root", "bio_sim_demo"), ("--trace-dir", "example_signal_traces")]:
        if not any(arg == flag or arg.startswith(flag + "=") for arg in args):
            args.extend([flag, str(ROOT / "build" / directory)])
    return run(["check-example-signals", *args])


if __name__ == "__main__":
    raise SystemExit(main())
