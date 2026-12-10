"""Compatibility data types returned by the native frontend."""
from dataclasses import dataclass, field


@dataclass
class ValueWidth:
    bits: int

    recurrence: bool = False
    unknown: bool = False

    evidence: set[str] = field(
        default_factory = set
    )


@dataclass
class DffWidthFamily:
    family: str

    observed_bits: int
    source_bits: int
    inferred_bits: int

    recurrence: bool
    unknown: bool

    status: str
    # PROVEN
    # BOUND_REQUIRED
    # UNKNOWN

    evidence: list[str] = field(
        default_factory = list
    )


@dataclass
class DffWidthInferenceResult:
    families: dict[
        str,
        DffWidthFamily
    ]

    proven_families: list[str]
    bound_required_families: list[str]
    unknown_families: list[str]

    proven_total_bits: int

    iterations: int
