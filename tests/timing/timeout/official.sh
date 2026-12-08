#!/usr/bin/env bash
set -euo pipefail
fixture=$(dirname "$(realpath "$0")")
exec bash "$fixture/../sampled_official.sh" "$@" program request_timeout 128 "$fixture/replay.cpp"
