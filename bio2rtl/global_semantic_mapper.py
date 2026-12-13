from __future__ import annotations
from pathlib import Path
import json
from .native_logic import request

OUTPINS = {'Y', 'Q', 'QB'}

def _load(p: Path): 
    return json.loads(Path(p).read_text())

def collect_semantic_contracts(root: Path)->list[dict]: 
    return _contracts(root, components_only=True)


def _contracts(root, *, components_only):
    try:
        documents = request(None, "collect_contracts", {"root": str(root), "components_only": components_only})
    except ValueError as exc:
        if str(exc).startswith("invalid json:"):
            _load(Path(str(exc).removeprefix("invalid json:").rsplit("\n", 1)[0]))
        raise
    return [json.loads(text) for text in documents]


def merge_semantic_contracts(root: Path, contracts: list[dict]|None = None)->dict: 
    try:
        result = request(None, "merge_contracts", {"root": str(Path(root).resolve()), "contracts": contracts})
    except ValueError as exc:
        if str(exc).startswith("comb collision "):
            raise ValueError(f"global {exc}") from exc
        raise
    if contracts:
        result["contracts"] = contracts
        _caller_values(result["contract"], contracts, "combinational_outputs")
    return result


def _caller_values(merged, contracts, outputs):
    # Preserve caller-owned tuples and object references across the JSON boundary.
    merged[outputs] = {k: v for c in contracts for k, v in c.get("combinational_outputs", {}).items()}
    for field in ("dffs", "latches", "primitives"):
        merged[field] = [v for c in contracts for v in c.get(field, [])]


def connectivity_audit(
    cells: list[dict],
    external_inputs: list[str],
    required_outputs: list[str],
    assignments: list[dict] | None = None,
) -> dict:
    return request(None, "connectivity_audit", {"cells": cells, "external_inputs": external_inputs,
                   "required_outputs": required_outputs, "assignments": assignments or []})

def map_global_semantic_core(
    root: Path,
    graph: dict,
    area_table: dict[str, float],
    primitive_library: dict,
    contracts: list[dict] | None = None,
    liveness: dict | None = None,
) -> dict:
    return request(None, "global_candidate", {"root": str(Path(root).resolve()), "graph": graph,
                   "area": area_table, "primitives": primitive_library, "contracts": contracts, "liveness": liveness})


def emit_global_candidate_dhir(root: Path, candidate: dict, graph: dict, *, filename: str = 'physical_dhir_global_candidate.json')->dict: 
    from .physical_ir import _raise_inspection_error

    try:
        result = request(None, "export_candidate", {"root": str(root), "candidate": candidate,
                                                   "graph": graph, "filename": str(filename)})
    except ValueError as error:
        _raise_inspection_error({"cells": candidate.get("cells"), "assignments": graph.get("assignments")}, error)
    result["histogram"] = dict(result["histogram"])
    return result
