#!/usr/bin/env bash
# Collect a positive witness in the same run as the complete readback and start.
set -euo pipefail
rtl=$(realpath "$1")
objects=$(realpath "$2")
image=$(realpath "$3")
transfers=$(realpath "$4")
out=$(realpath -m "$5")
program=$(realpath "$6")
checker=$(realpath "$7")
case ${8:-} in
    '') export BIO2RTL_PREFIX_RETAIN_DIVIDER=0 ;;
    --retain-divider) export BIO2RTL_PREFIX_RETAIN_DIVIDER=1 ;;
    *) exit 2 ;;
esac
fixture=$(dirname "$(realpath "$0")")
mkdir -p "$out"
cd "$out"
echo '{"status":"INCOMPLETE"}' >result.json
bash "$fixture/build_observer.sh" "$rtl" "$objects" "$fixture/prefix.cpp" "$out"
cp "$program/"{program.bin,program.dis} .
export BIO2RTL_PREFIX_TRANSFERS="$transfers"
echo '{"status":"INCOMPLETE"}' >transactions.json
/usr/bin/time -f '%e %M %x' -o resources.tsv "$checker" "$(basename "$program")" "$out/observe" --imem "$image" >transactions.tmp
mv transactions.tmp transactions.json
sha256sum "$image" "$transfers/handshake/result.json" >inputs.sha256
