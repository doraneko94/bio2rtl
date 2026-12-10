"""Compatibility functions for the Rust truth table minimizer."""
from .native_logic import request, tuple_expr


def _table(names, ones, dontcares):
    return {"names": list(names), "ones": [list(map(int, row)) for row in ones],
            "dontcares": [list(map(int, row)) for row in dontcares]}


def minimize_truth_table(var_names, ones, dontcares=()):
    return tuple_expr(request(None, "minimize", _table(var_names, ones, dontcares)))


def minimize_truth_table_candidates(var_names, ones, dontcares=(), max_candidates=32):
    payload = _table(var_names, ones, dontcares)
    payload["candidates"] = max_candidates
    return [tuple_expr(expr) for expr in request(None, "minimize", payload)]
