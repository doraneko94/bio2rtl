#!/usr/bin/env bash
# Check the host image on independent simulator buses and preserve both binaries.
set -euo pipefail
images=$(realpath "$1")
inputs=$(realpath "$2")
sim=$(realpath "$3")
observer=$(realpath "$4")
checker=$(realpath "$5")
out=$(realpath -m "$6")
fixture=$(dirname "$(realpath "$0")")
core=0
for name in count32 count64 count4x8 shift32 crc32; do
    image="$images/$name/imem.bin"
    dir="$out/$name"
    mkdir -p "$dir"
    bash "$fixture/replay.sh" "$sim" "$image" "$core" "$dir/readback"
    (
        cd "$dir"
        echo '{"status":"INCOMPLETE"}' >result.json
        cp "$inputs/$name/"{program.bin,program.dis} .
        /usr/bin/time -f '%e %M %x' -o resources.tsv \
            "$checker" "$name" "$observer" --imem "$image" >result.tmp
        mv result.tmp result.json
    )
    core=$(( (core+1)%4 ))
done
