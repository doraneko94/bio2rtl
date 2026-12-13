"""Call the Rust logic synthesizer from Python stages that still consume tuple expressions."""
import atexit
import errno
import json
import os
from pathlib import Path
import subprocess
import threading

_worker = None
_owner = None
_worker_key = None
_lock = threading.Lock()


def _close():
    global _worker
    if _worker is not None and _owner == os.getpid():
        _worker.stdin.close()
        _worker.stdout.close()
        _worker.wait()
    _worker = None


atexit.register(_close)


def _fork_child():
    global _worker, _lock
    if _worker is not None:
        _worker.stdin.close()
        _worker.stdout.close()
    _worker = None
    _lock = threading.Lock()


if hasattr(os, "register_at_fork"):
    os.register_at_fork(after_in_child=_fork_child)


def request(binary, op, payload):
    global _worker, _owner, _worker_key
    if binary:
        command = binary if isinstance(binary, list) else [binary]
    else:
        from .cli import _command
        command = _command()
    key = (command, os.getcwd())
    with _lock:
        if _worker is None or _worker_key != key or _worker.poll() is not None:
            _close()
            _worker = subprocess.Popen([*command, "logic-service"], stdin=subprocess.PIPE,
                                       stdout=subprocess.PIPE, text=True, bufsize=1)
            _owner, _worker_key = os.getpid(), key
        _worker.stdin.write(json.dumps({"op": op, "input": payload}) + "\n")
        _worker.stdin.flush()
        line = _worker.stdout.readline()
        if not line:
            raise RuntimeError(f"Rust logic synthesizer exited with status {_worker.wait()}")
        result = json.loads(line)
        if "error" in result:
            message = result["error"]
            prefix = "[Errno 2] No such file or directory: '"
            if message.startswith(prefix) and message.endswith("'"):
                raise FileNotFoundError(errno.ENOENT, os.strerror(errno.ENOENT), message[len(prefix):-1])
            path, sep, detail = message.rpartition(": ")
            if sep and Path(path).is_absolute() and detail.endswith(f"(os error {errno.ENOENT})"):
                raise FileNotFoundError(errno.ENOENT, os.strerror(errno.ENOENT), path)
            raise ValueError(message)
        return result["result"]


def tuple_expr(x):
    return tuple(map(tuple_expr, x)) if isinstance(x, list) else x


def projected_expr(value, container=list):
    """Decode a computed tuple embedded in a projection read from JSON, or the reverse."""
    if isinstance(value, dict):
        if "$tuple" in value:
            return projected_expr(value["$tuple"], tuple)
        return projected_expr(value["$list"], list)
    if isinstance(value, list):
        return container(projected_expr(item, container) for item in value)
    return value


def request_project(op, root, **options):
    from .project_inputs import _config_location, config_path
    config = _config_location(root)
    try:
        return request(None, op, {
            "root": str(Path(root)), "config": str(config), **options,
        })
    except ValueError as error:
        if str(error) == f"project config not found: {config}":
            config_path(root)
        raise


def project_state(root, kind, **options):
    return request_project("project_state", Path(root).resolve(), kind=kind, **options)


def recurrence(root, kind):
    try:
        return request(None, "discover_recurrence", {"build": str(Path(root) / "build"), "kind": kind})
    except ValueError as exc:
        reason = str(exc)
        if reason.startswith("'") and reason.endswith("'"):
            import ast
            raise KeyError(ast.literal_eval(reason)) from exc
        raise
