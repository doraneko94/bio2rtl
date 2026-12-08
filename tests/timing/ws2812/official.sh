#!/usr/bin/env bash
set -euo pipefail
fixture=$(dirname "$(realpath "$0")")
exec bash "$fixture/../sampled_official.sh" "$@" program ws2812 131 "$fixture/replay.cpp"
