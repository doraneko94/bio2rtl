from __future__ import annotations
from pathlib import Path
import os
from .native_logic import project_state, tuple_expr
from .neutral_bindings import _increment_expression


def infer_guard_basis_values(phase: dict, tab: dict, e: list, ei: dict[str, int])->dict[str, int]:
    """Recover basis truth values implied by the direct-FSM branch selected by a legal edge.

    This recovers semantic information even when the source register was subsequently
    quotient/eliminated (for example a shift-register match predicate).  Values are emitted
    only when every matching direct-FSM entry agrees, so ambiguity is fail-closed.
    """
    return project_state(Path.cwd(), "guard_basis", phase=phase, table=tab, event=str(e[ei["event"]]),
                         **{"class": int(e[ei["class"]]), "next_class": int(e[ei["next_class"]])})


def legal_edge_samples(root: Path, event: str|None = None)->list[dict]:
    """Return deterministic legal-edge samples with representative semantic and guard values.

    Legal-product tuple spellings are intentionally schema-neutral here.  Phase labels,
    sampled input values, and scalar fields are interpreted through recovered topology
    rather than legacy I2C field names such as ``sda``/``event_sda``.
    """
    return project_state(root, "legal_edges", event=event)


def discover_projected_predicate_role(root: Path, *, role: str, event: str, target_fn,
                                      phase: str|None = 'L', max_features: int = 6,
                                      candidate_predicates: list[str]|None = None)->dict:
    """Exact legal-domain synthesis of a Boolean architecture role.

    Candidate atoms are phase40 predicate-basis entries that already have proof-backed
    semantic->physical projections.  A legal edge may leave an atom unspecified; such atoms are
    expanded as wildcards.  We search feature subsets in increasing size and accept only a subset
    for which no physical valuation is assigned both role values.  Unreachable valuations become
    don't-cares for exact minimization.
    """
    root = Path(root)
    prepared = project_state(root, "prepare_role_samples", role=role, event=event,
                             phase=None if phase is None else str(phase))
    if "failure" in prepared:
        return prepared["failure"]
    rows = []
    for row in prepared["rows"]:
        try:
            target = bool(target_fn(row))
        except Exception:
            continue
        rows.append({"semantic": row["semantic"], "guard_basis_values": row["guard_basis_values"], "target": target})
    result = project_state(root, "projected_role", role=role, event=event, phase=phase, rows=rows, inputs=prepared["inputs"],
                           max_features=int(max_features), candidate_predicates=candidate_predicates)
    if "abstract_expression" in result:
        result["abstract_expression"] = tuple_expr(result["abstract_expression"])
    return result


def _role(root, kind, certificate=None, **options):
    result = (project_state(root, "emit_role", name=certificate) if certificate
              else project_state(root, kind, **options))
    if not os.environ.get("BIO2RTL_RUST_FRONTEND"):
        if "abstract_expression" in result:
            abstract = result["abstract_expression"]
            if kind == "shared_increment":
                result["physical_expression"] = _increment_expression(abstract, result["physical_expression"])
            result["abstract_expression"] = tuple_expr(abstract)
        if kind == "shift_clock" and "expression" in result:
            result["expression"] = tuple_expr(result["expression"])
        for proof in result.get("proofs", []):
            if "abstract_expression" in proof:
                proof["abstract_expression"] = tuple_expr(proof["abstract_expression"])
    return result


def discover_direct_state_advance_role(root: Path)->dict:
    return _role(root, "direct_advance")


def emit_direct_state_advance_role(root: Path)->dict:
    return _role(root, "direct_advance", "direct_state_advance_role")


def discover_shared_counter_increment_role(root: Path)->dict:
    """Discover the proof-backed increment enable for a shared counter.

    The target is the increment-source semantic counter advancing by one on a legal rising edge.
    Already-proved architecture roles may participate as candidate atoms.  All static projection
    metadata is resolved once before legal-row enumeration so B20 proof search remains practical.
    """
    return _role(root, "shared_increment")


def emit_shared_counter_increment_role(root: Path)->dict:
    return _role(root, "shared_increment", "shared_counter_increment_role")


def discover_event_latch_residual_clear_role(root: Path)->dict:
    """Discover a minimal safe asynchronous clear for a proof-backed 1-bit event latch.

    The semantic clear rule is a conjunction of predicate-basis literals.  When the latch is
    already zero, asserting clear is observationally/idempotently irrelevant, so those rows are
    don't-cares.  On live-latch legal LOW-phase rows we search the smallest subset of *projectable*
    rule literals whose three-valued short-circuit conjunction exactly equals the full semantic
    guard.  The resulting role is qualified by clock-low because it realizes a pre-rising-edge
    asynchronous clear.
    """
    return _role(root, "clear_latch")

def emit_event_latch_residual_clear_role(root: Path)->dict:
    return _role(root, "clear_latch", "event_latch_residual_clear_role")

def discover_shift_clock_role(root: Path)->dict:
    """Discover a minimal legal-domain clock-enable for the proof-backed shift quotient.

    The target is the actual semantic shift-rule enable on legal pre-rising states.  We search
    over the factorized control state, directly projected modulo-state bits, and event latch.
    Unreachable physical valuations are don't-cares.  No recovered-predicate DAG or protocol
    signal name participates in discovery.
    """
    return _role(root, "shift_clock")

def emit_shift_clock_role(root: Path)->dict:
    return _role(root, "shift_clock", "shift_clock_role")


def discover_control_branch_roles(root: Path, max_features: int = 6)->dict:
    """Discover Boolean branch discriminators for ambiguous factorized-control families.

    For every (event, semantic source-control-state) with more than one legal next control
    state, synthesize only the *varying physical target-code bits*.  Candidate atoms come from
    proof-backed semantic predicate projections plus phase-specific shared-counter equality
    projections.  No historical branch net name is consulted.
    """
    return _role(root, "control_branches", max_features=max_features)


def emit_control_branch_roles(root: Path)->dict:
    return _role(root, "control_branches", "control_branch_roles")
