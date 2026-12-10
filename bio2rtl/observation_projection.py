from pathlib import Path
import json

from .native_logic import recurrence


def discover_observation_source_projection(root: Path) -> dict:
    return recurrence(root, "observation_source_projection")


def emit_observation_source_projection(root: Path) -> dict:
    result = discover_observation_source_projection(root)
    path = Path(root) / "build/generated_certificates/observation_source_projection.json"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(result, indent=2, sort_keys=True) + "\n")
    return result
