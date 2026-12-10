"""Compatibility data types returned by the native frontend."""
from dataclasses import dataclass, field
from .ir import IRBlock


@dataclass
class StateSSADefinition:
    name: str
    base_state: str

    block_id: int
    address: int | None

    kind: str


@dataclass
class StateSSAResult:
    blocks: list[IRBlock]

    phi_count: int

    definitions: dict[
        str,
        StateSSADefinition
    ]

    versions_per_state: dict[
        str,
        int
    ]

    remaining_state_writes: int

    unversioned_state_defs: list[
        tuple[int, int | None, str]
    ] = field(
        default_factory = list
    )

    unversioned_state_uses: list[
        tuple[int, int | None, str]
    ] = field(
        default_factory = list
    )
