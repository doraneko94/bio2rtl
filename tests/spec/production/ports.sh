#!/usr/bin/env bash
set -euo pipefail
for device in AVR32DA28 STM32G031K8; do
    bash src/spec/sample_port/link.sh "$1" "$2" "$device"
done
