#!/usr/bin/env python3
from __future__ import annotations
from pathlib import Path
import json, hashlib
from .native_logic import request, tuple_expr as _tuple_result
from .proof_bitset import exact_equivalence


def load(p): 
    return json.loads(Path(p).read_text())
def sha(p): 
    return hashlib.sha256(Path(p).read_bytes()).hexdigest()

def tuple_expr(x): 
    return normalize_complements(x, {})


def expand_named(e, comb, stack=()):
    if not isinstance(e, (list, tuple)) or not e:
        return e
    return _tuple_result(request(None, "boolean_proof", {"kind": "expand", "expression": e,
                                                         "comb": comb, "stack": stack}))


def normalize_complements(e, qb_to_q):
    if not isinstance(e, (list, tuple)) or not e:
        return e
    return _tuple_result(request(None, "boolean_proof", {"kind": "normalize", "expression": e,
                                                         "complements": qb_to_q}))


def eq(a, b, qb_to_q, max_vars = 20): 
    return exact_equivalence(normalize_complements(a, qb_to_q), normalize_complements(b, qb_to_q), max_vars = max_vars)

def merge_contracts(root: Path, contracts: list[dict] | None = None):
    from .global_semantic_mapper import _caller_values, _contracts
    cs = contracts or _contracts(root, components_only=False)
    result = request(None, "mapping_proof", {"kind": "merge", "contracts": cs})
    result["contracts"] = cs
    _caller_values(result, cs, "comb")
    return result


def verify_global_semantic_map(root: Path, mapfile: Path, *, output_name: str = 'GLOBAL_SEMANTIC_MAP_PROOF.json')->dict: 
    return request(None, "mapping_proof", {"kind": "verify", "root": str(Path(root).resolve()),
                   "mapfile": str(mapfile), "output_name": str(output_name)})

