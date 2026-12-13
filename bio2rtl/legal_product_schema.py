"""Access legal-product fields and sampled phases through the native schema reader."""
from .native_logic import request


def _query(lp, kind, **options):
    product = {"edge_tuple": lp.get("edge_tuple", []), "state_tuple": lp.get("state_tuple", []),
               "topology": lp.get("topology") or {}}
    try:
        return request(None, "legal_schema", {"product": product, "kind": kind, **options})
    except ValueError as error:
        if str(error).startswith("key:"):
            raise KeyError(str(error)[4:]) from error
        if str(error) == "edge index out of range":
            raise IndexError("list index out of range") from error
        raise


def edge_index(lp: dict) -> dict:
    return _query(lp, "edge_index")


def state_index(lp: dict) -> dict:
    return _query(lp, "state_index")


def phase_level_map(lp: dict) -> dict:
    return dict(_query(lp, "levels"))


def phase_label(lp: dict, raw: object) -> str:
    return _query(lp, "phase", raw=raw)


def data_fields(lp: dict) -> tuple:
    return tuple(_query(lp, "data"))


def busy_fields(lp: dict) -> tuple:
    return tuple(_query(lp, "busy"))


def shared_counter_field(lp: dict) -> tuple:
    return tuple(_query(lp, "counter"))


def event_sample(lp: dict, edge: list, ei: dict | None = None) -> int:
    return _query(lp, "sample", edge=edge, indices=ei)


def scalar_source_fields(lp: dict) -> list[str]:
    return _query(lp, "scalars")
