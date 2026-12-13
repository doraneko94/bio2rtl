"""Natural-storage contract and proof APIs backed by the Rust compiler."""
from pathlib import Path

from .native_logic import project_state, tuple_expr


def _decode(row):
    for dff in row.get("dffs", ()):
        dff["d_expr"] = tuple_expr(dff["d_expr"])
    for conflict in row.get("first_conflicts", ()):
        conflict["q"] = tuple(conflict["q"])
        conflict["projected"] = [tuple(value) for value in conflict["projected"]]
    for key in ("pattern", "key", "a", "b"):
        if key in row:
            row[key] = tuple(row[key])
    for bank in row.get("contracts", {}).values():
        _decode(bank)
    return row


def _query(root, action, **options):
    try:
        return project_state(root, "natural_storage", request={"action": action, **options})
    except ValueError as exc:
        if str(exc).startswith("key:"):
            raise KeyError(str(exc)[4:]) from exc
        if str(exc).startswith("missing storage row "):
            raise StopIteration from exc
        raise


def derive_single_edge_natural_storage_contract(phase: dict, entry: dict, reset_net="proto_reset"):
    return _decode(_query(Path.cwd(), "abstract", phase=phase, entry=entry, reset=reset_net))


def derive_from_files(phase_path, dhir_path):
    return [_decode(r) for r in _query(Path.cwd(), "files", phase=str(phase_path), architecture=str(dhir_path))]


def derive_legal_product_control_conditioned_contract(root, entry, control_encoding_plan, reset_net="proto_reset"):
    row = _decode(_query(root, "legal", entry=entry, plan=control_encoding_plan, reset=reset_net, split=False))
    if "control_encoding_plan" in row:
        row["control_encoding_plan"] = control_encoding_plan
    return row


def derive_phase_split_legal_product_contract(root, entry, control_encoding_plan, context_registers=None, reset_net="start_reset"):
    return _decode(_query(root, "legal", entry=entry, plan=control_encoding_plan, reset=reset_net,
                          split=True, context=context_registers))


def prove_phase_split_contract_against_legal_product(root, split, control_encoding_plan):
    return _query(root, "prove", contract=split, plan=control_encoding_plan)
