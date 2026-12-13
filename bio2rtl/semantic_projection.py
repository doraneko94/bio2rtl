from __future__ import annotations
from pathlib import Path
from .native_logic import project_state, request


def V(n): 
    return ['VAR', str(n)]
def N(x): 
    return ['NOT', x]
def _junction(op, operands):
    # A Python tuple is an opaque operand, while a nested list can be flattened.
    shapes = [(x[0], len(x[1])) if isinstance(x, list) and len(x) == 2
              and isinstance(x[0], str) and isinstance(x[1], list) else None for x in operands]
    layout = request(None, "group_operands", {"op": op, "shapes": shapes})

    def operand(ref):
        value = operands[ref[0]]
        return value if len(ref) == 1 else value[1][ref[1]]

    if layout[0] == "CONST":
        return layout
    if layout[0] == op:
        return [op, [operand(ref) for ref in layout[1]]]
    return operand(layout)


def A(*xs):
    return _junction("AND", xs)


def O(*xs):
    return _junction("OR", xs)


def gpio_core_input_map(root: Path) -> dict[int, str]:
    nets = project_state(root, "project_input_nets")
    return {int(bit): net for bit, net in nets.items()}


def global_clock_reset(root: Path) -> tuple[str, str]:
    return tuple(project_state(root, "project_clock_reset"))


def load_hold_naming(bank: dict)->list[dict]: 
    """Deterministic generic naming/orientation policy for synchronous load/hold banks."""
    return project_state(Path.cwd(), "bank_names", bank=bank)


def non_dff_state_pair(root: Path, source: str|None = None): 
    """Return deterministic Q/QB names for a recovered 1-bit non-DFF semantic state.

    Naming is derived from the semantic source, not from a generated component or a
    benchmark-specific interface-binding cache.  This keeps legal-role discovery acyclic.
    """
    v = project_state(root, "latch_pair", source=source)
    return tuple(v) if v is not None else None


def semantic_state_pairs(root: Path, source: str, current_banks: list[dict]|None = None): 
    v = project_state(root, "state_pairs", source=str(source), banks=current_banks)
    return list(map(tuple, v)) if v is not None else None


def reuse_exact_helper(root: Path, e): 
    """Replace an expression by an already-produced named helper when structurally exact.

    This is a cost/graph-reuse decision only; helper names have no semantic significance.
    """
    return project_state(root, "reuse", expression=e)

def semantic_eq_expr(root: Path, source: str, value: int, current_banks: list[dict]|None = None, *, reuse_helpers: bool = True): 
    return project_state(root, "equal", source=str(source), value=int(value), banks=current_banks, reuse=reuse_helpers)

def semantic_predicate_expr(root: Path, pred: dict, current_banks: list[dict]|None = None, *, reuse_helpers: bool = True): 
    return project_state(root, "predicate", predicate=pred, banks=current_banks, reuse=reuse_helpers)


def resolve_shift_observation_bit(root: Path, semantic_source: str, bit: int)->str: 
    """Resolve a semantic old-shift bit through the proof-backed quotient observation plan."""
    return project_state(root, "shift_bit", source=str(semantic_source), bit=int(bit))


def external_input_bit(root: Path, bit: int)->str: 
    return project_state(root, "external_input_net", bit=int(bit))


def load_data_exprs(root: Path, bank: dict)->list: 
    return project_state(root, "load_data", bank=bank)

def discover_load_hold_binding(root: Path)->dict|None: 
    return project_state(root, "load_hold")
