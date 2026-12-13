"""Compatibility data types returned by the native frontend."""
from dataclasses import dataclass, field


@dataclass
class FamilyUpdateSite:
    family: str

    block_id: int
    address: int | None

    destination: str
    kind: str

    args: list[str]


@dataclass
class FamilyLoopBound:
    family: str

    update_sites: list[
        FamilyUpdateSite
    ] = field(
        default_factory = list
    )

    branch_sites: list[
        FamilyUpdateSite
    ] = field(
        default_factory = list
    )

    initial_constants: set[int] = field(
        default_factory = set
    )

    increment_constants: set[int] = field(
        default_factory = set
    )

    decrement_constants: set[int] = field(
        default_factory = set
    )

    shift_left_amounts: set[int] = field(
        default_factory = set
    )

    shift_right_amounts: set[int] = field(
        default_factory = set
    )


@dataclass
class LoopBoundAnalysis:
    families: dict[
        str,
        FamilyLoopBound
    ]
