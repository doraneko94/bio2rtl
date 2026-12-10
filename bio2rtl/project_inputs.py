from __future__ import annotations
from pathlib import Path
import json, os, subprocess
from .cli import _command
from .native_logic import request
try: 
    import tomllib
except ModuleNotFoundError:  # Python 3.10
    import tomli as tomllib


def _config_location(root: Path) -> Path:
    root = Path(root).resolve()
    if override := os.environ.get("BIO2RTL_WORKSPACE_CONFIG"):
        return (root / Path(override).expanduser()).resolve()
    return root / "input/bio2rtl.toml"


def config_path(root: Path) -> Path:
    p = _config_location(root)
    if not p.is_file():
        source = "BIO2RTL_WORKSPACE_CONFIG" if os.environ.get("BIO2RTL_WORKSPACE_CONFIG") else "project config"
        raise FileNotFoundError(f"{source} not found: {p}")
    return p


SUPPORTED_SCHEMA = "bio2rtl-project-v1.1"
SUPPORTED_CLOCK_MODE = "io_edges"
SUPPORTED_TECHNOLOGY = "TR-1um"
SUPPORTED_IO_SUPPORTS = {"auto", "direct", "sda_io", "gpio_io", "gpio_o"}


def load_config_file(path: Path) -> dict: 
    p = Path(path).expanduser().resolve()
    if not p.is_file(): 
        raise FileNotFoundError(f'project config not found: {p}')
    result = subprocess.run([*_command(), "read-config", str(p)], capture_output=True, text=True)
    if result.returncode:
        message = result.stderr.strip()
        if os.environ.get("BIO2RTL_RUST_FRONTEND"):
            raise ValueError(message)
        # Preserve the Python API's TOMLDecodeError (including its line and column).
        if "TOML parse error" in message:
            tomllib.loads(p.read_text(encoding="utf-8"))
        start = message.find(str(p) + ": ")
        raise ValueError(message[start:] if start >= 0 else message)
    return json.loads(result.stdout)


def load_config(root: Path) -> tuple[Path, dict]: 
    p = config_path(root)
    return p, load_config_file(p)


def dis_path(root: Path) -> Path: 
    root = Path(root).resolve()
    env = os.environ.get('BIO2RTL_WORKSPACE_DIS')
    if env: 
        p = Path(env).expanduser()
        if not p.is_absolute(): 
            p = root/p
        p = p.resolve()
        if not p.is_file(): 
            raise FileNotFoundError(f'BIO2RTL_WORKSPACE_DIS not found: {p}')
        return p
    cfgp, cfg = load_config(root)
    try:
        return Path(request(None, "configured_dis", {"root": str(root), "config": str(cfgp),
                                                     "program": cfg.get("program")}))
    except ValueError as exc:
        raise FileNotFoundError(str(exc)) from exc
