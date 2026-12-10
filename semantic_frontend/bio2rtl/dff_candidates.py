"""Compatibility data types returned by the native frontend."""
from dataclasses import dataclass


@dataclass
class DffCandidateResult:
    stack_candidates: set[str]

    excluded_register_families: set[str]

    unresolved_register_families: set[str]

    dead_stack_families: set[str]

    total_stack_candidates: int

    total_excluded_registers: int
