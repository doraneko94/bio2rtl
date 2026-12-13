"""Compatibility data types returned by the native frontend."""
from dataclasses import dataclass, field
from .ir import IRBlock


@dataclass
class BackEdge:
    source: int
    target: int


@dataclass
class PhiClassification:
    block_id: int
    block_start: int

    destination: str

    incoming: dict[int, str]

    backedge_predecessors: list[int]

    kind: str


@dataclass
class StateExtractionResult:
    blocks: list[IRBlock]

    back_edges: list[BackEdge]

    phi_nodes: list[PhiClassification]

    state_phis: list[PhiClassification]

    mux_phis: list[PhiClassification]

    malformed_phis: list[
        tuple[int, str]
    ] = field(
        default_factory = list
    )

    missing_phi_predecessors: list[
        tuple[int, str, list[int]]
    ] = field(
        default_factory = list
    )

    extra_phi_predecessors: list[
        tuple[int, str, list[int]]
    ] = field(
        default_factory = list
    )
