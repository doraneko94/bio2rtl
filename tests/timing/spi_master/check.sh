#!/usr/bin/env bash
set -euo pipefail
fixture=$(dirname "$(realpath "$0")")
exec bash "$fixture/../sampled_build.sh" "$@" "$fixture" spi_master_pins phase sync1 sync2 x3 x4 x5 x6 x7 pad_data
