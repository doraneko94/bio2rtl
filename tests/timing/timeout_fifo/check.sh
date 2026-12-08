#!/usr/bin/env bash
set -euo pipefail
fixture=$(dirname "$(realpath "$0")")
exec bash "$fixture/../sampled_build.sh" "$@" "$fixture" timeout_fifo_pins phase sync1 sync2 x1 x2 x3 x4 x5 x6 x7 x8 x9 x10 x11 x12 x13 pad_data
