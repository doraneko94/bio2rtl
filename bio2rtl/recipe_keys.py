"""Content selectors and encoding plans computed by the Rust mapper."""
from pathlib import Path

from .native_logic import request
from .project_inputs import config_path


def _select(root, selection, **options):
    return request(None, "select_recipe", {"selection": selection, "root": str(Path(root).resolve()), **options})


def semantic_control_shape(root: Path) -> dict:
    return _select(root, "control_shape")


def event_semantic_shape(root: Path) -> dict:
    return _select(root, "event_shape")


def event_semantic_selector(root: Path) -> str:
    return _select(root, "event_selector")


def control_semantic_selector(root: Path) -> str:
    return _select(root, "control_selector")


def resolve_cached_control_encoding_plan(root: Path) -> dict | None:
    return _select(root, "control_encoding")


def component_recipe_keys(root: Path) -> dict[str, str]:
    return _select(root, "component_keys", config=str(config_path(root)))
