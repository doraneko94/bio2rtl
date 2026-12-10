#!/usr/bin/env bash
set -euo pipefail
fixture=$(dirname "$(realpath "$0")")
exec bash "$fixture/../sampled_build.sh" "$@" "$fixture" onewire_master_pins phase sync1 sync2 x3 x4 x5 x6 pad_data pad_oe
