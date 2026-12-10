from __future__ import annotations

import os
from .native_logic import request
from copy import deepcopy
from typing import Iterable

def analyze_semantic_liveness(contracts: Iterable[dict], graph: dict) -> dict:
    """Find named combinational roles that can affect the physical core boundary.

    The roots are the real top-level outputs plus every combinational net that can
    influence retained state or an explicitly preserved primitive/latch.  Named
    combinational roles outside this transitive dependency closure are semantically
    valid but physically unobservable and therefore need not be mapped.
    """

    return request(None, "mapping_proof", {"kind": "liveness", "contracts": list(contracts), "graph": graph})


def prune_contract_for_liveness(contract: dict, liveness: dict) -> dict:
    """Return a mapping-only contract with dead named combinational roles removed."""

    return prune_contracts_for_liveness([contract], liveness)[0]


def prune_contracts_for_liveness(contracts: Iterable[dict], liveness: dict) -> list[dict]:
    contracts = list(contracts)
    pruned = request(None, "mapping_proof", {"kind": "prune", "contracts": contracts, "liveness": liveness})
    if os.environ.get("BIO2RTL_RUST_FRONTEND"):
        return pruned
    for i, (source, row) in enumerate(zip(contracts, pruned)):
        original = deepcopy(source)
        original["combinational_outputs"] = {
            k: v for k, v in (original.get("combinational_outputs") or {}).items()
            if str(k) in row["combinational_outputs"]
        }
        original["interface_outputs"] = row["interface_outputs"]
        original["liveness_pruned_outputs"] = row["liveness_pruned_outputs"]
        pruned[i] = original
    return pruned
