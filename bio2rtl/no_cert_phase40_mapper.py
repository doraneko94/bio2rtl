"""Map Phase40 state onto physical cells using the native conservative mapper."""
from pathlib import Path

from .native_logic import project_state, request_project, tuple_expr


def _next_bit_expr(root, phase, event, reg, bit, bitinfo):
    nxt, current, rules = project_state(
        root, "direct_bit_update", phase=phase, event=event, register=reg, bit=bit,
        bindings=[[r, b, row] for (r, b), row in bitinfo.items()],
    )
    return tuple_expr(nxt), tuple_expr(current), rules


def map_no_cert_phase40_fallback(root: Path, dhir_path: Path, module: str, out_name: str):
    return request_project("direct_map", root, dhir=str(dhir_path), module=module, output=str(out_name))
