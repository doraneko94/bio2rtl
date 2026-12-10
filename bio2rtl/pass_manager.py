"""Compatibility API for transactional architectural certificate passes."""
from dataclasses import dataclass, asdict
from pathlib import Path
import os
import sys

from .native_logic import request


@dataclass(frozen = True)
class LegacyPass: 
    name: str
    command: tuple[str, ...]
    optional_patterns: tuple[str, ...] = ()
    description: str = ''

    def classify_failure(self, text: str) -> str: 
        return request(None, "classify_failure", {"patterns": self.optional_patterns, "message": text})


def default_architecture_passes(root: Path) -> list[LegacyPass]:
    specs = request(None, "legacy_pass_commands", {"root": str(root), "interpreter": sys.executable})
    return [LegacyPass(row["name"], tuple(row["command"]), tuple(row["optional_patterns"]), row["description"])
            for row in specs]


def run_pass_manager(root: Path, passes: list[LegacyPass] | None = None, *, fail_on_internal_error: bool = True) -> dict:
    try:
        return request(None, "run_passes", {"root": str(Path(root).resolve()),
                                           "fail_on_internal_error": fail_on_internal_error,
                                           "passes": [asdict(p) for p in passes or ()],
                                           "environment": dict(os.environ) if passes else {}})
    except ValueError as error:
        if str(error).startswith("generic pass "):
            raise RuntimeError(str(error)) from error
        raise
