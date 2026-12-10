"""Generate architectural certificates through the native proof engine."""
from pathlib import Path
from typing import Any
import json

from .native_logic import request


def _load(p: Path) -> dict[str, Any]:
    return json.loads(p.read_text())


def _context(semantic_dir: Path) -> dict[str, Any]:
    try:
        data = request(None, "core_context", {"semantic_dir": str(semantic_dir)})
    except ValueError as exc:
        if str(exc).startswith("invalid json:"):
            _load(Path(str(exc).removeprefix("invalid json:")))
        if str(exc).startswith("key:"):
            raise KeyError(str(exc)[4:]) from exc
        if str(exc).startswith("index:"):
            raise IndexError(str(exc)[6:]) from exc
        raise
    indices = data["indices"]
    phase, q, lp = (json.loads(data[key]) for key in ("phase", "q", "lp"))
    return {
        "semantic_dir": semantic_dir,
        "phase_path": semantic_dir / "phase40.ir.json",
        "q_path": semantic_dir / "behavioral_quotient.json",
        "lp_path": semantic_dir / "legal_product.json",
        "phase": phase,
        "q": q,
        "lp": lp,
        "tracked": q["tracked_registers"],
        "ti": dict(indices["tracked"]),
        "classes": dict(zip(indices["classes"], q["classes"])),
        "reachable": indices["reachable"],
        "storage": dict(zip(indices["storage"], phase["storage_optimization"]["register_storage"])),
        "ei": dict(indices["edges"]),
    }


def _prove(ctx, out, part, target=None):
    data = {key: ctx[key] for key in ("phase", "q", "lp")}
    data.update({key: str(ctx[key]) for key in ("phase_path", "q_path", "lp_path")})
    return request(None, "core_proof", {"context": data, "semantic_dir": str(ctx["semantic_dir"]),
                                        "out": str(out), "pass": part, "target": target})


def generate_canonical(ctx: dict, out: Path) -> dict:
    return _prove(ctx, out, "canonical")


def generate_control(ctx: dict, out: Path, canonical_target: str | None) -> dict:
    return _prove(ctx, out, "control", canonical_target)


def generate_shift(ctx: dict, out: Path) -> dict:
    return _prove(ctx, out, "shift")


def generate_stage6_generic(semantic_dir: Path, out: Path) -> dict:
    return request(None, "core_proof", {"semantic_dir": str(semantic_dir), "out": str(out)})
