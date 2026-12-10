"""Binding-cache compatibility functions backed by the Rust project model."""
from pathlib import Path
import json

from .native_logic import project_state, tuple_expr


def _cache(root: Path) -> dict:
    path = Path(root) / "technology/neutral_interface_binding_cache_v1.json"
    if not path.exists():
        return {"version": "missing", "entries": []}
    return json.loads(path.read_bytes())


def resolve_control_interface_binding(root: Path, *, include_roles: bool = True) -> dict | None:
    return project_state(root, "interface_binding", component="control", include_roles=include_roles)


def resolve_oe_interface_binding(root: Path) -> dict | None:
    return project_state(root, "interface_binding", component="output_enable")


def resolve_event_interface_binding(root: Path) -> dict | None:
    return project_state(root, "interface_binding", component="event")


def resolve_shift_interface_binding(root: Path, *, include_roles: bool = True) -> dict | None:
    plan = project_state(root, "interface_binding", component="shift", include_roles=include_roles)
    return _shift_expressions(plan)


def _shift_expressions(plan):
    if plan and plan.get("resolved_from") == "encoding/interface plan + legal-domain shift-clock role":
        gate = plan["clock_gate"]
        gate["enable_expression"] = tuple_expr(gate["enable_expression"])
    return plan


def _increment_expression(layout, expression):
    # The minimized phase role is a tuple. A projected predicate was loaded from JSON.
    if layout == ["VAR", "phase_role"]:
        return tuple_expr(expression)
    if isinstance(layout, list) and layout and layout[0] not in ("VAR", "CONST"):
        return [_increment_expression(part, term) for part, term in zip(layout, expression)]
    return expression


def resolve_shared_counter_interface_binding(root: Path, *, include_roles: bool = True) -> dict | None:
    plan, layout = project_state(root, "interface_binding", component="shared_counter",
                                 include_roles=include_roles, include_expression_layout=True)
    return _counter_expressions(plan, layout)


def _counter_expressions(plan, layout):
    if layout is not None and plan and "increment_enable_expression" in plan:
        plan["increment_enable_expression"] = _increment_expression(layout, plan["increment_enable_expression"])
    return plan


def resolve_direct_state_interface_binding(root: Path, *, include_roles: bool = True) -> dict | None:
    return project_state(root, "interface_binding", component="direct_state", include_roles=include_roles)


def resolve_load_hold_bank_binding(root: Path) -> dict | None:
    return project_state(root, "interface_binding", component="load_hold")


def resolve_comb_output_binding(root: Path, component_class: str) -> dict | None:
    return _output_expressions(project_state(root, "combinational_binding", component=component_class))


def _output_expressions(plan):
    if plan and plan.get("binding_discovery_from_semantic_authority_complete"):
        plan["outputs"] = {name: tuple_expr(expr) for name, expr in plan["outputs"].items()}
    return plan


def discover_load_hold_bank_shapes(root: Path) -> dict:
    return project_state(root, "bank_shapes")
