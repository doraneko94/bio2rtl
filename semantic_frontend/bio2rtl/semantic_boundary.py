"""Compatibility data types returned by the native frontend."""
from __future__ import annotations
from dataclasses import dataclass, field


@dataclass(frozen = True)
class SemanticBoundary:
    block_id: int

    reads_external_input: bool
    writes_external_output: bool

    input_kinds: tuple[str, ...]
    output_kinds: tuple[str, ...]


@dataclass
class SemanticBoundaryResult:
    boundaries: dict[
        int,
        SemanticBoundary,
    ]

    input_blocks: set[int] = field(
        default_factory = set
    )

    output_blocks: set[int] = field(
        default_factory = set
    )
