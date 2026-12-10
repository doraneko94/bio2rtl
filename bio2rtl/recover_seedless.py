"""Compatibility API for Rust physical-state recovery and inventory comparison."""
from pathlib import Path

from .native_logic import request


def recover_seedless_dhir(phase_path: Path, cert_dir: Path):
    phase = Path(phase_path)
    try:
        return request(None, "inventory", {"kind": "recover", "phase": str(phase.resolve()),
                       "certificates": str(Path(cert_dir).resolve())})
    except ValueError:
        # Retain the public API's OSError when the phase file cannot be opened.
        with phase.open("rb"):
            pass
        raise


def compare_normalized_inventory(dhir, trusted):
    try:
        return request(None, "inventory", {"kind": "compare", "recovered": dhir, "trusted": trusted})
    except ValueError as exc:
        if str(exc).startswith("unknown trusted role: "):
            raise KeyError(str(exc).removeprefix("unknown trusted role: ")) from exc
        raise


def _expr_changed_bits_for_self_reg(expr, reg, width):
    return set(request(None, "inventory", {"kind": "changed_bits", "expression": expr,
                       "register": reg, "width": int(width)}))


def _natural_realization_domain(phase, reg, semantic_bits=None):
    try:
        return request(None, "inventory", {"kind": "domain", "phase": phase, "register": reg,
                       "semantic_bits": None if semantic_bits is None else list(map(int, semantic_bits))})
    except ValueError as exc:
        if str(exc) == f"missing storage row {reg}":
            raise KeyError(reg) from exc
        raise
