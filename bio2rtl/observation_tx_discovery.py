"""Compatibility API for the Rust observation-output synthesizer."""
from pathlib import Path

from .native_logic import project_state
from .neutral_bindings import _output_expressions


def discover_observation_tx_binding(root: Path) -> dict | None:
    return _output_expressions(project_state(root, "observation_tx"))
