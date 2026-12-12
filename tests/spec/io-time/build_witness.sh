#!/usr/bin/env bash
# Link the test observer against the stock upstream Verilated APB model.
set -euo pipefail
if [[ $# != 3 ]]; then echo 'usage: bash build_witness.sh BIO_SIM VERILATOR_OBJECT_DIR EXECUTABLE' >&2; exit 2; fi
rtl=$(realpath "$1")
obj=$(realpath "$2")
vr=$(sed -n 's/^VERILATOR_ROOT = //p' "$obj/Vbio_bdma_wrapper.mk")
runtime=("$obj/verilated.o" "$obj/verilated_fst_c.o" "$obj/verilated_threads.o")
if [[ -f "$obj/verilated_save.o" ]]; then runtime+=("$obj/verilated_save.o"); fi
here=$(dirname "$(realpath "$0")")
c++ -std=c++17 -O2 -I"$rtl/sim" -I"$obj/../sim" -I"$obj" -I"$vr/include" -I"$vr/include/vltstd" \
    "$here/witness.cpp" "$obj/Vbio_bdma_wrapper__ALL.a" "${runtime[@]}" -lz -pthread -o "$3"
