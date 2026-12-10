#!/usr/bin/env bash
set -euo pipefail
fixture=$(dirname "$(realpath "$0")")
exec bash "$fixture/../../timing/sampled_build.sh" "$@" "$fixture" fifo_pins phase sync1 sync2 x{1..12} x14 pad_data
