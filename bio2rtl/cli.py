"""Compatibility entry point for the Rust bio2rtl executable."""
from __future__ import annotations

import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
from zipfile import is_zipfile

__version__ = "1.2.1"


def _command() -> list[str]:
    if override := os.environ.get("BIO2RTL_RUST_FRONTEND"):
        return [override]
    root = Path(__file__).resolve().parents[1]
    manifest = root / "Cargo.toml"
    if manifest.is_file() and (cargo := shutil.which("cargo")):
        return [cargo, "run", "--release", "--quiet", "--locked", "--manifest-path",
                str(manifest), "--bin", "bio2rtl", "--"]
    if installed := shutil.which("bio2rtl-rs"):
        return [installed]
    target = Path(os.environ.get("CARGO_TARGET_DIR", root / "target"))
    executable = "bio2rtl.exe" if os.name == "nt" else "bio2rtl"
    local = target / "release" / executable
    if manifest.is_file() and local.is_file():
        return [str(local.resolve())]
    # The optional Python console script may precede the installed compiler in PATH.
    for directory in os.get_exec_path():
        candidate = shutil.which(executable, path=directory)
        if candidate:
            with open(candidate, "rb") as stream:
                header = stream.read(2)
                # pip's Windows console launcher embeds its Python entry point in a ZIP.
                if header == b"#!" or (header == b"MZ" and is_zipfile(stream)):
                    continue
            return [str(Path(candidate).resolve())]
    raise FileNotFoundError("install the Rust compiler from the bio2rtl checkout, "
                            "or set BIO2RTL_RUST_FRONTEND to the installed bio2rtl executable")


def json_command(command: str, root: Path) -> dict:
    result = subprocess.run([*_command(), command, str(root)], capture_output=True, text=True)
    if result.returncode:
        raise ValueError(result.stderr.strip())
    return json.loads(result.stdout)


def main(argv: list[str] | None = None) -> int:
    try:
        return subprocess.run([*_command(), *(sys.argv[1:] if argv is None else argv)]).returncode
    except OSError as error:
        print(f"bio2rtl: ERROR: {error}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    raise SystemExit(main())
