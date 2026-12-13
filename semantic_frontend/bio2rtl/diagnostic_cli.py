"""Python representations of the native frontend analysis result."""
import json
import os
import subprocess
from dataclasses import dataclass
from pathlib import Path

from .cli import launcher, run
from .ir import IRBlock, IROp
from .dff_candidates import DffCandidateResult
from .dff_width_infer import DffWidthFamily, DffWidthInferenceResult
from .final_state import FinalState, FinalStateResult
from .logical_state import LogicalStateAnalysis, LogicalStateFamily
from .loop_bound import FamilyLoopBound, FamilyUpdateSite, LoopBoundAnalysis
from .observable_cone import ObservableConeResult, ObservableRoot
from .semantic_boundary import SemanticBoundary, SemanticBoundaryResult
from .ssa_opt import SSAOptimizationResult
from .state_extract import BackEdge, PhiClassification, StateExtractionResult
from .state_ssa import StateSSADefinition, StateSSAResult


def print_header(
    text: str,
) -> None:

    print()
    print("=" * 72)
    print(text)
    print("=" * 72)


def require(
    condition: bool,
    message: str,
) -> None:

    if not condition:

        raise RuntimeError(
            message
        )


# ============================================================
# Main
# ============================================================


def decode_ir_blocks(rows) -> list[IRBlock]:
    return [
        IRBlock(**{**row, "ops": [IROp(**op) for op in row["ops"]]})
        for row in rows
    ]


def decode_recovery(result, blocks):
    phis = [
        PhiClassification(**{**p, "incoming": {int(k): v for k, v in p["incoming"].items()}})
        for p in result["phi_nodes"]
    ]
    state_phis = [phi for phi in phis if phi.kind == "STATE"]
    extracted = StateExtractionResult(
        blocks, [BackEdge(**edge) for edge in result["back_edges"]], phis,
        state_phis, [phi for phi in phis if phi.kind == "MUX"],
    )
    families = {"STACK": {}, "REGISTER": {}}
    grouped = 0
    for row in result["families"]:
        members = [phis[i] for i in row["members"]]
        family = LogicalStateFamily(
            base_name=row["base_name"], source_kind=row["source_kind"], members=members,
            destinations=sorted(phi.destination for phi in members),
            header_blocks=row["header_blocks"], initial_values=set(row["initial_values"]),
            feedback_values=set(row["feedback_values"]),
        )
        families[family.source_kind][family.base_name] = family
        grouped += len(members)
    return extracted, LogicalStateAnalysis(
        families["STACK"], families["REGISTER"], [], len(state_phis), grouped,
    )


def decode_observable(result) -> ObservableConeResult:
    return ObservableConeResult(
        roots=[ObservableRoot(**row) for row in result["roots"]],
        **{key: set(values) for key, values in result.items() if key != "roots"},
    )


def decode_boundaries(rows) -> SemanticBoundaryResult:
    result = SemanticBoundaryResult({})
    for row in rows:
        block = row["block_id"]
        reads = row["reads_external_input"]
        outputs = tuple(row["output_kinds"])
        result.boundaries[block] = SemanticBoundary(block, reads, bool(outputs),
                                                    ("GPIO_READ",) if reads else (), outputs)
        if reads:
            result.input_blocks.add(block)
        if outputs:
            result.output_blocks.add(block)
    return result


@dataclass
class FrontendIR:
    instruction_count: int
    cfg_block_count: int
    state_ssa: StateSSAResult
    optimized: SSAOptimizationResult
    extracted: StateExtractionResult
    logical: LogicalStateAnalysis
    observable: ObservableConeResult
    boundaries: SemanticBoundaryResult
    dff_candidates: DffCandidateResult
    width_sources: dict[str, list[str]] | None = None
    inferred_widths: DffWidthInferenceResult | None = None
    loop_bounds: LoopBoundAnalysis | None = None
    final_state: FinalStateResult | None = None


def decode_loop_bounds(raw) -> LoopBoundAnalysis:
    families = {}
    for name, row in raw["families"].items():
        fields = dict(row)
        for key in ("update_sites", "branch_sites"):
            fields[key] = [FamilyUpdateSite(**v) for v in fields[key]]
        for key in ("initial_constants", "increment_constants", "decrement_constants",
                    "shift_left_amounts", "shift_right_amounts"):
            fields[key] = set(fields[key])
        families[name] = FamilyLoopBound(**fields)
    return LoopBoundAnalysis(families)


def decode_widths(inferred) -> DffWidthInferenceResult:
    return DffWidthInferenceResult(**{
        **inferred, "families": {k: DffWidthFamily(**v) for k, v in inferred["families"].items()},
    })


def decode_final_state(raw) -> FinalStateResult:
    return FinalStateResult({name: FinalState(**v) for name, v in raw["states"].items()},
                            raw["total_bits"], raw["unproven"])


def decode_dff_candidates(storage) -> DffCandidateResult:
    keys = ("stack_candidates", "excluded_register_families", "unresolved_register_families",
            "dead_stack_families")
    return DffCandidateResult(**{k: set(storage[k]) for k in keys},
                              total_stack_candidates=len(storage["stack_candidates"]),
                              total_excluded_registers=len(storage["excluded_register_families"]))


def analyze_frontend(disassembly: Path) -> FrontendIR:
    extended = bool(os.environ.get("BIO2RTL_RUST_FRONTEND"))
    command = [*launcher()["_command"](), "recover-state" if extended else "recover-frontend", disassembly]
    if extended:
        output = json.loads(subprocess.check_output(command))
    else:
        result = subprocess.run(command, capture_output=True)
        if result.returncode:
            # Preserve filesystem exceptions for callers that supply a missing or unreadable input.
            with Path(disassembly).open("rb"):
                pass
            message = result.stderr.decode().strip().removeprefix("bio2rtl-rs: ")
            if message == "no instructions in disassembly":
                message = f"No instructions parsed from {disassembly}"
            raise RuntimeError(message)
        output = json.loads(result.stdout)
    result = output["state_ssa"]
    blocks = decode_ir_blocks(result["blocks"])
    definitions = {}
    for name, definition in result["definitions"].items():
        definition["base_state"] = definition.pop("base")
        definitions[name] = StateSSADefinition(**definition)
    # Rust rejects any remaining STATE_WRITE during SSA conversion.
    state = StateSSAResult(blocks, result["phi_count"], definitions, result["versions"],
                           remaining_state_writes=0)
    optimized = output["optimized"]
    optimized["blocks"] = decode_ir_blocks(optimized["blocks"])
    optimized = SSAOptimizationResult(**optimized)
    extracted, logical = decode_recovery(output["recovery"], optimized.blocks)
    return FrontendIR(result["instruction_count"], result["cfg_block_count"], state, optimized,
                      extracted, logical, decode_observable(output["observable"]),
                      decode_boundaries(output["boundaries"]), decode_dff_candidates(output["storage"]),
                      output["storage"].get("width_sources") if extended else None,
                      decode_widths(output["widths"]["inferred"]) if "widths" in output else None,
                      decode_loop_bounds(output["widths"]["loop_bounds"])
                      if "loop_bounds" in output.get("widths", {}) else None,
                      decode_final_state(output["widths"]["final_state"])
                      if "final_state" in output.get("widths", {}) else None)
