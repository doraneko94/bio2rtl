"""Dispatch historical test commands to the Rust suite with the same status lines."""
from pathlib import Path
import subprocess
import sys


def run(test_filter, *checks):
    cmd = ["cargo", "test", "--locked", "--lib", test_filter, "--", "--nocapture"]
    result = subprocess.run(cmd, cwd=Path(__file__).resolve().parents[1],
                            capture_output=True, text=True)
    labels = [f"{check}: PASS" for check in checks]
    if result.returncode or not set(labels).issubset(result.stdout.splitlines()):
        sys.stderr.write(result.stderr + result.stdout)
        raise SystemExit(result.returncode or 1)
    print(*labels, sep="\n")
