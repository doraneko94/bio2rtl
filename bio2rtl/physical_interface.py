from __future__ import annotations
from pathlib import Path
from .cli import json_command
from .native_logic import request


def io_input_net(cfg: dict, io: dict) -> str:
    return request(None, "io_name", {"source": str((cfg.get("clock") or {}).get("source", "")),
                                     "name": str(io["name"])})


def gpio_input_map_from_config(cfg: dict) -> dict[int, str]:
    return {int(io["gpio"]): io_input_net(cfg, io) for io in cfg.get("io", [])}


def _resolve_io_support(kind: str, requested: str, name: str, bit: int) -> str:
    return request(None, "io_support", {"kind": kind, "requested": str(requested or "auto"),
                                        "name": name, "bit": bit})


def infer_physical_intent(root: Path) -> dict:
    return json_command("io-intent", root)


def resolve_core_interface(root: Path, *, write_report: bool = False) -> dict:
    return json_command("report-core-interface" if write_report else "core-interface", root)


def resolve_physical_support(root: Path, *, write_report: bool = True) -> dict:
    return json_command("report-physical-support" if write_report else "physical-support", root)
