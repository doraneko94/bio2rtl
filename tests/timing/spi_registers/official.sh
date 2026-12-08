#!/usr/bin/env bash
set -euo pipefail
fixture=$(dirname "$(realpath "$0")")
exec bash "$fixture/../sampled_official.sh" "$@" program spi_registers 256 "$fixture/replay.cpp"
