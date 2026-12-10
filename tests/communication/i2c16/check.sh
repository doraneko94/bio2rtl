#!/usr/bin/env bash
set -euo pipefail
here=$(dirname "$(realpath "$0")")
bash "$here/build.sh" "$1" "$3" "$4"
for layout in full-bank dabao-console; do
    bash "$here/../../timing/sampled_replay.sh" "$here/replay.cpp" "$1" "$2" "$3/$layout" "$3/$layout/load.json"
done
