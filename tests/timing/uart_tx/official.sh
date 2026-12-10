#!/usr/bin/env bash
set -euo pipefail
fixture=$(dirname "$(realpath "$0")")
exec bash "$fixture/../sampled_official.sh" "$@" program uart_tx 1000 "$fixture/replay.cpp"
