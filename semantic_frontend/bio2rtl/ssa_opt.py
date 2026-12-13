"""Compatibility data types returned by the native frontend."""
from dataclasses import dataclass, field
from .ir import IRBlock


@dataclass
class SSAOptimizationResult:
    blocks: list[IRBlock]

    operations_before: int
    operations_after: int

    copies_removed: int
    trivial_phis_removed: int
    dead_operations_removed: int

    iterations: int

    preserved_before: dict[str, int]
    preserved_after: dict[str, int]

    missing_definitions: list[
        tuple[int, int | None, str]
    ] = field(
        default_factory = list
    )

    duplicate_definitions: list[str] = field(
        default_factory = list
    )
