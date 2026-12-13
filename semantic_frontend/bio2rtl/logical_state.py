"""Compatibility data types returned by the native frontend."""
from dataclasses import dataclass, field
from .state_extract import PhiClassification


@dataclass
class LogicalStateFamily:
    base_name: str

    source_kind: str
    # "STACK" or "REGISTER"

    members: list[
        PhiClassification
    ] = field(
        default_factory = list
    )

    destinations: list[str] = field(
        default_factory = list
    )

    header_blocks: list[int] = field(
        default_factory = list
    )

    initial_values: set[str] = field(
        default_factory = set
    )

    feedback_values: set[str] = field(
        default_factory = set
    )


@dataclass
class LogicalStateAnalysis:
    stack_families: dict[
        str,
        LogicalStateFamily
    ]

    register_families: dict[
        str,
        LogicalStateFamily
    ]

    unknown_state_phis: list[
        PhiClassification
    ]

    total_state_phis: int

    grouped_state_phis: int
