"""Compatibility data types returned by the native frontend."""
from dataclasses import dataclass, field


@dataclass
class ObservableRoot:
    block_id: int
    address: int | None
    kind: str

    values: list[str]


@dataclass
class ObservableConeResult:
    roots: list[ObservableRoot]

    root_values: set[str]

    live_values: set[str]

    live_definition_values: set[str]

    live_state_phi_destinations: set[str]

    dead_state_phi_destinations: set[str]

    live_stack_families: set[str]

    live_register_families: set[str]

    dead_stack_families: set[str]

    dead_register_families: set[str]

    missing_definitions: list[str] = field(
        default_factory = list
    )
