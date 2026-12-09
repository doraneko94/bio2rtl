#!/usr/bin/env bash
set -euo pipefail

# Prepare the optional BIO C toolchain for the TR-1um flow in the
# ISHI-kai OpenSUSI-TR10 WSL image. For FPGA or chip selection, see README.md.

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
BIO_SIM=${BIO_SIM:-"$ROOT/../bio-sim"}

run_root() {
    if [ "$(id -u)" -eq 0 ]; then
        "$@"
    else
        sudo "$@"
    fi
}

if [ -r /proc/sys/kernel/osrelease ] && ! grep -qi microsoft /proc/sys/kernel/osrelease; then
    echo "NOTE: use the ISHI-kai OpenSUSI-TR10 WSL image for the TR-1um demo."
fi

if ! command -v cargo >/dev/null; then
    echo "Install stable Rust (rustc and cargo) before running this script." >&2
    exit 1
fi

run_root apt-get update
run_root apt-get install -y git python3-venv python3-pip binutils-riscv64-linux-gnu

cd "$ROOT"

# A .venv copied from Windows has Scripts/python.exe instead of bin/python.
# Recreate it when it is not a usable Linux virtual environment.
if [ ! -x .venv/bin/python ]; then
    if [ -e .venv ]; then
        echo "Recreating incompatible or incomplete .venv for Linux/WSL."
        rm -rf .venv
    fi
    python3 -m venv .venv
fi

VENV_PY="$ROOT/.venv/bin/python"
"$VENV_PY" -m pip install -U pip
"$VENV_PY" -m pip install "ziglang==0.16.0"
# Replace the prior editable-package launcher when upgrading an existing environment.
cargo install --locked --path . --root "$ROOT/.venv" --bin bio2rtl --force

ZIG_VERSION=$("$VENV_PY" -m ziglang version)

if [ "$ZIG_VERSION" != "0.16.0" ]; then
    echo "ERROR: Expected Zig 0.16.0, got $ZIG_VERSION" >&2
    exit 1
fi

if [ ! -f "$BIO_SIM/sw/build.zig" ]; then
    if [ -e "$BIO_SIM" ]; then
        echo "ERROR: $BIO_SIM exists but is not a baochip/bio-sim checkout." >&2
        exit 1
    fi
    git clone https://github.com/baochip/bio-sim.git "$BIO_SIM"
fi

command -v riscv64-linux-gnu-objdump >/dev/null
"$VENV_PY" - <<'PY'
import ziglang
print("ziglang: PASS")
PY

echo ""
echo "bio2rtl environment: PASS"
echo "Activate later with: source $ROOT/.venv/bin/activate"
echo "bio-sim: $BIO_SIM"
"$ROOT/.venv/bin/bio2rtl" --version
echo "Quick demo: source .venv/bin/activate && bio2rtl run-bio-sim-example $BIO_SIM set_after_3_rises"
