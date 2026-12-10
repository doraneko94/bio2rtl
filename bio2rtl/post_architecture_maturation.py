"""Recover the direct-state recurrence and generate its dependent certificates."""
from pathlib import Path

from .native_logic import recurrence, request_project


def discover_direct_state_recurrence(root: Path) -> dict:
    return recurrence(root, "direct_state_recurrence")


def mature_post_architecture_certificates(root: Path) -> dict:
    return request_project("mature_architecture", root)
