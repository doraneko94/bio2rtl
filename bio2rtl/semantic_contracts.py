"""Technology-neutral component contracts from the Rust compiler."""
from pathlib import Path

from .native_logic import project_state, projected_expr, tuple_expr
from .neutral_bindings import _counter_expressions, _output_expressions, _shift_expressions


def resolve_control_encoding_plan(root: Path, recipe_cache: dict, neutral_cache: dict, keys: dict) -> dict:
    plan = project_state(root, "encoding_plan", recipes=recipe_cache, neutral=neutral_cache, keys=keys)
    # Return the caller's nested Python objects when the selected plan came from that caller.
    source = plan["resolved_from"]
    if source == "physical_control_recipe":
        plan = {**recipe_cache["recipes"]["phase_factorized_control"]["control_encoding_plan"], "resolved_from": source}
    elif source == "neutral_control_contract":
        plan = {**neutral_cache["contracts"]["phase_factorized_control"]["control_encoding_plan"], "resolved_from": source}
    return plan


def _control_state_physical_codes(ctrl: dict, plan: dict):
    codes = project_state(Path.cwd(), "control_codes", control=ctrl, plan=plan)
    return {int(state): tuple(pair) for state, pair in codes.items()}


def _contract(root, generator, **options):
    needs_layout = generator == "shared_counter_latch"
    result = project_state(root, "lower_component", generator=generator,
                           include_expression_layout=needs_layout, **options)
    if needs_layout:
        result, layout = result
        _counter_expressions(result["neutral_interface_binding"], layout)
    elif generator == "quotient_state_bank":
        _shift_expressions(result["neutral_interface_binding"])
    elif generator == "bound_boolean_dag":
        _output_expressions(result["neutral_interface_binding"])
    natural = generator == "natural_event_state"
    for name, expression in result["combinational_outputs"].items():
        result["combinational_outputs"][name] = projected_expr(expression) if natural else tuple_expr(expression)
    for flop in result.get("dffs", []):
        flop["d_expr"] = projected_expr(flop["d_expr"], tuple) if natural else tuple_expr(flop["d_expr"])
    for primitive in result.get("primitives", []):
        if "input_expr" in primitive:
            primitive["input_expr"] = tuple_expr(primitive["input_expr"])
    for record in (result, result["derivation"]):
        if "control_encoding_plan" in record and "control_encoding_plan" in options:
            record["control_encoding_plan"] = options["control_encoding_plan"]
    return result


def derive_shift_quotient_contract(root: Path) -> dict:
    return _contract(root, 'quotient_state_bank')


def derive_shared_counter_latch_contract(root: Path, control_encoding_plan: dict | None = None) -> dict:
    return _contract(root, 'shared_counter_latch', control_encoding_plan=control_encoding_plan)


def derive_event_detector_contract(root: Path) -> dict:
    return _contract(root, 'scheduler_event_detector')


def derive_natural_event_state_contract(root: Path) -> dict:
    return _contract(root, 'natural_event_state', python_types=True)


def derive_phase_factorized_control_contract(root: Path, control_encoding_plan: dict | None = None) -> dict:
    return _contract(root, 'factorized_control', control_encoding_plan=control_encoding_plan)


def derive_open_drain_oe_contract(root: Path, control_encoding_plan: dict | None = None) -> dict:
    return _contract(root, 'single_state_recurrence', control_encoding_plan=control_encoding_plan)


def derive_direct_state_contract(root: Path) -> dict:
    return _contract(root, 'modulo_state_recurrence')


def derive_load_hold_bank_contract(root: Path) -> dict:
    return _contract(root, 'load_hold_banks')


def derive_natural_async_latch_contract(root: Path) -> dict:
    return _contract(root, 'natural_async_latch')


def derive_static_quiescent_gpio_contract(root: Path) -> dict:
    return _contract(root, 'static_quiescent_gpio')


def derive_bound_combinational_contract(root: Path, component_class: str) -> dict:
    return _contract(root, 'bound_boolean_dag', component=component_class)


def generate_semantic_neutral_contracts(root: Path, control_encoding_plan: dict | None = None) -> dict:
    return project_state(root, "generate_contracts", control_encoding_plan=control_encoding_plan)
