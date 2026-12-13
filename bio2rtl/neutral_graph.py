"""Compatibility API for deriving the technology-neutral component graph."""
from pathlib import Path

from .native_logic import request
from .project_inputs import config_path


def _graph(root, action):
    return request(None, "component_graph", {
        "root": str(Path(root).resolve()), "config": str(config_path(root)), "action": action,
    })


def neutral_graph_selector(root: Path) -> str:
    return _graph(root, "selector")


def _core_boundary(root: Path, cfg: dict) -> tuple[set[str], set[str]]:
    inputs, outputs = _graph(root, "boundary")
    return set(inputs), set(outputs)


def derive_neutral_graph_plan(root: Path) -> dict:
    return _graph(root, "plan")


def resolve_neutral_graph_plan(root: Path) -> dict | None:
    return derive_neutral_graph_plan(root)


def emit_neutral_component_graph(root: Path) -> dict:
    return _graph(root, "emit")
