from __future__ import annotations

import json
import os
from pathlib import Path

from .native_logic import request, tuple_expr
from .proof_bitset import expr_vars as _expr_vars_contract


def extract_boolean_sequential_contract(recipe: dict, selector_sha256: str | None = None, *,
                                        allow_primitives: bool = False,
                                        preserve_clock_nets: set[str] | None = None) -> dict:
    """Extract the Boolean recurrence and state elements of a mapped component."""
    binary = os.environ.get("BIO2RTL_RUST_FRONTEND")
    result = request(binary, "mapping_proof", {
        "kind": "extract", "recipe": recipe, "selector_sha256": selector_sha256,
        "allow_primitives": allow_primitives, "preserve_clock_nets": sorted(preserve_clock_nets or ()),
    })
    if not binary:
        # The original Python API represented expressions as immutable tuples.
        for expressions in [result["combinational_outputs"],
                            *(latch[field] for latch in result["latches"]
                              for field in ("set_input_exprs", "reset_input_exprs"))]:
            for net, expr in expressions.items():
                expressions[net] = tuple_expr(expr)
        for dff in result["dffs"]:
            dff["d_expr"] = tuple_expr(dff["d_expr"])
        for primitive in result["primitives"]:
            primitive["input_expr"] = tuple_expr(primitive["input_expr"])
    return result


def _tupleize(x): 
    if isinstance(x, list): 
        return tuple(_tupleize(v) for v in x)
    if isinstance(x, dict): 
        return {k: _tupleize(v) for k, v in x.items()}
    return x


def map_boolean_sequential_contract(contract, area, component=None, name_prefix="fb"):
    return request(None, "map_contract", {"contract": contract, "component": component,
                   "name_prefix": name_prefix, "primitive_library": None})


def map_neutral_component_contract(contract, area, primitive_library, component=None, name_prefix="fb"):
    return request(None, "map_contract", {"contract": contract, "component": component,
                   "name_prefix": name_prefix, "primitive_library": primitive_library})


def save_contract(path: Path|str, d: dict): 
    Path(path).write_text(json.dumps(d, indent = 2, sort_keys = True)+'\n')
