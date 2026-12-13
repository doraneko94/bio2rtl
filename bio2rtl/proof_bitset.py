"""Legacy Boolean proof API backed by the Rust bit-parallel evaluator."""
import os
from .native_logic import request


def expr_vars(e, out=None):
    out = set() if out is None else out
    out.update(request(None, "boolean_proof", {"kind": "variables", "expression": e}))
    return out


def truth_bits(e, variables: list[str], max_vars: int = 20) -> tuple[int, int]:
    try:
        table = request(None, "boolean_proof", {"kind": "table", "expression": e,
                        "variables": list(map(str, variables)), "max_vars": max_vars})
    except ValueError as exc:
        if not os.environ.get("BIO2RTL_RUST_FRONTEND") and str(exc).startswith("unknown proof input "):
            raise KeyError(str(exc).removeprefix("unknown proof input ")) from exc
        raise
    return int(table["hex"], 16), table["checks"]


def exact_equivalence(a, b, max_vars: int = 20) -> dict:
    result = request(None, "boolean_proof", {"kind": "equivalent", "a": a, "b": b, "max_vars": max_vars})
    if os.environ.get("BIO2RTL_RUST_FRONTEND"):
        return result
    ordered = {k: result[k] for k in ("equivalent", "variables", "checks")}
    if "counterexample" in result:
        ordered["counterexample"] = {k: result["counterexample"][k] for k in ("env", "a", "b")}
    return ordered
