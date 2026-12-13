"""Compatibility data types returned by the native frontend."""
from dataclasses import dataclass


@dataclass(frozen = True)
class FinalState:
    family: str
    width: int
    proof: str


@dataclass
class FinalStateResult:
    states: dict[str, FinalState]
    total_bits: int
    unproven: list[str]
