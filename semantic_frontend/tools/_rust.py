"""Run a historical frontend tool through the native compiler."""
from pathlib import Path
import sys


def run(command):
    sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
    from bio2rtl.cli import main
    raise SystemExit(main([command, *sys.argv[1:]]))
