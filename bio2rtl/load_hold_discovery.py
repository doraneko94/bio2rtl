from pathlib import Path
import json

from .native_logic import recurrence


def discover_load_hold_semantic_recurrence(root: Path) -> dict:
    return recurrence(root, "load_hold_semantic_recurrence")


def emit_load_hold_semantic_recurrence(root: Path) -> dict:
    result = discover_load_hold_semantic_recurrence(root)
    path = Path(root) / "build/generated_certificates/load_hold_semantic_recurrence.json"
    path.write_text(json.dumps(result, indent=2, sort_keys=True) + "\n")
    return result
