"""Python object adapters for native Physical DHIR tools."""
from collections import Counter
from pathlib import Path
import json
import os
import subprocess

from .cli import _command
from .native_logic import request


def _inspect(ir, action, **options):
    try:
        return request(None, "inspect_physical", {"ir": ir, "action": action, **options})
    except ValueError as error:
        _raise_inspection_error(ir, error)


def _raise_inspection_error(ir, error):
    message = str(error)
    kind, _, detail = message.partition(":")
    if kind == "key":
        raise KeyError(detail) from error
    if message == "version":
        raise ValueError(f"unsupported Physical DHIR: {ir.get('version')}") from error
    if kind in ("cell", "duplicate"):
        cell = ir["cells"][int(detail)]
        raise ValueError(f"bad cell: {cell}" if kind == "cell" else f"duplicate cell name {cell['name']}") from error
    if kind in ("lhs", "rhs"):
        reason = "non-net assignment lhs" if kind == "lhs" else "non-structural assignment rhs"
        raise ValueError(f"{reason}: {ir['assignments'][int(detail)]}") from error
    if message.startswith("missing area for "):
        raise KeyError(message.removeprefix("missing area for ")) from error
    raise error


def histogram(ir: dict) -> Counter:
    return Counter(dict(_inspect(ir, "histogram")))


def validate(ir: dict) -> None:
    _inspect(ir, "validate")


def emit_structural_sv(ir: dict, path: Path | str) -> None:
    if not os.environ.get("BIO2RTL_RUST_FRONTEND"):
        validate(ir)
        ir["module"], ir["ports"]
    subprocess.run([*_command(), "emit-verilog", str(path)], input=json.dumps(ir), text=True, check=True)


def dump(ir: dict, path: Path | str) -> None:
    _inspect(ir, "dump", path=str(path))


def component_summary(ir: dict, cell_area: dict[str, float] | None = None) -> dict:
    area = None if cell_area is None else {k: float(n) for k, n in cell_area.items()}
    return _inspect(ir, "summary", area=area)
