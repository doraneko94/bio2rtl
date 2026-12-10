#!/usr/bin/env bash
set -euo pipefail
fixture=$(dirname "$(realpath "$0")")
exec bash "$fixture/../../timing/sampled_official.sh" "$@" program fifo8 512 "$fixture/replay.cpp"
