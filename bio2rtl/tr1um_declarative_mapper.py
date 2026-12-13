"""Compatibility entry point for native TR-1um cell mapping."""
from pathlib import Path
import json
import os

from .native_logic import request
from .project_inputs import config_path

ROOT = Path(__file__).resolve().parents[1]


def map_project(root: Path = ROOT, recipe_cache_path: Path | None = None,
                neutral_cache_path: Path | None = None, dhir_path: Path | None = None):
    root = Path(root).resolve()
    tech = root / "technology"
    config = config_path(root)
    arch = Path(dhir_path) if dhir_path is not None else root / "build/architecture_ir_v16_stage3_seedless.json"
    recipe = recipe_cache_path or os.environ.get("BIO2RTL_RECIPE_CACHE", tech / "tr1um_component_recipe_cache_v1.json")
    neutral = neutral_cache_path or os.environ.get("BIO2RTL_NEUTRAL_CONTRACT_CACHE", tech / "neutral_component_contract_cache_v1.json")
    project = {"root": str(root), "config": str(config), "recipe_cache": str(Path(recipe).resolve()),
               "neutral_cache": str(Path(neutral).resolve())}
    try:
        return request(None, "map_project", {**project, "architecture_path": str(arch)})
    except ValueError as error:
        if not str(error).startswith("architecture input: "):
            raise
        # Preserve Python's file/JSON exceptions and its UTF-16/32 and BOM handling.
        architecture = json.loads(arch.read_bytes())
        return request(None, "map_project", {**project, "architecture": architecture})


def main():
    report = map_project()
    print(json.dumps({k: v for k, v in report.items() if k != "component_summary"}, indent=2, sort_keys=True))


if __name__ == "__main__":
    main()
