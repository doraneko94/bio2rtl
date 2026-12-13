"""Compatibility entry point for the standalone native semantic compiler."""
from functools import lru_cache
from pathlib import Path
from runpy import run_path
import sys


@lru_cache(maxsize=1)
def launcher():
    # Both source packages historically use the name bio2rtl.
    return run_path(str(Path(__file__).resolve().parents[2] / "bio2rtl/cli.py"))


@lru_cache(maxsize=1)
def _object_service():
    return run_path(str(Path(__file__).resolve().parents[2] / "bio2rtl/native_logic.py"))["request"]


def object_request(op, payload):
    return _object_service()(launcher()["_command"](), op, payload)


def main() -> None:
    status = launcher()["main"](["semantic-frontend", *sys.argv[1:]])
    if status:
        raise SystemExit(status)


def run(args):
    reports = {k: v for k, v in vars(args).items() if k not in {"disassembly", "backend", "output"} and v is not None}
    argv = ["semantic-frontend", str(args.disassembly), "--output", str(args.output), "--backend", args.backend]
    for key, path in reports.items():
        argv.extend(["--" + key.replace("_", "-"), str(path)])
    status = launcher()["main"](argv)
    if status:
        raise SystemExit(status)


def __getattr__(name):
    from . import diagnostic_cli
    return getattr(diagnostic_cli, name)


if __name__ == "__main__":
    main()
