"""Discover and record the components that own the recovered state."""
from pathlib import Path

from .native_logic import project_state


def build_semantic_component_manifest(root: Path) -> dict:
    return project_state(root, "lower_component", generator="manifest")


def emit_semantic_component_manifest(root: Path) -> dict:
    return project_state(root, "lower_component", generator="manifest", write=True)
