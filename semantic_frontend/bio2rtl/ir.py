from dataclasses import dataclass, field
from typing import Optional


@dataclass
class IROp: 
    kind: str

    dst: Optional[str] = None

    args: list[str] = field(
        default_factory = list
    )

    target: Optional[int] = None

    address: Optional[int] = None

    comment: str = ""

    def __str__(self) -> str:
        from .cli import object_request
        try:
            return object_request("format_ir_op", vars(self))
        except ValueError as error:
            if str(error) == "list index out of range":
                raise IndexError(str(error)) from error
            if str(error).startswith("unsupported format string"):
                raise TypeError(str(error)) from error
            raise


@dataclass
class IRBlock: 
    id: int
    start: int

    ops: list[IROp]

    successors: list[int]
    predecessors: list[int]
