"""Compatibility interface for the Rust export-fullchip command."""
from pathlib import Path
import json
import sys

from .cli import json_command


def export(root: Path) -> dict:
    return json_command("export-fullchip", root)


if __name__ == "__main__":
    root = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).resolve().parents[1]
    print(json.dumps(export(root), indent=2, sort_keys=True))
