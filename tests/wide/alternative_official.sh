#!/usr/bin/env bash
# Join each C implementation's existing mapped proof to official retirements.
set -euo pipefail
cli=$(realpath "$1")
control=$(realpath "$2")
joiner=$(realpath "$3")
projection=$(realpath "$4")
source=$(realpath "$5")
peripherals=$(realpath "$6")
out=$(realpath -m "$7")
yosys=$(realpath "$(command -v "$8")")
here=$(dirname "$(realpath "$0")")
shift 8
mutation=()
if [[ ${1:-} == --check-alu-mutants ]]; then mutation=(--check-alu-mutants); shift; fi
programs=("$@")
if [[ ${#programs[@]} == 0 ]]; then programs=(count32 count64 count4x8 shift32 crc32); fi
variant=$(basename "$source")
for name in "${programs[@]}"; do
    input="$source/$name"
    floor=$(awk -v opt="$variant" -v name="$name" '$1==opt && $2==name {print $3}' "$here/alternative_official.tsv")
    [[ "$floor" == PASS || "$floor" == NOT_TESTED || "$floor" == UNKNOWN || "$floor" == UNSUPPORTED ]]
    for mode in registered-bus-imem registered-bus-dabao; do
        cpu="$out/$name/$mode"
        mkdir -p "$cpu/$name"
        printf '{"L3":"NOT_TESTED"}\n' >"$cpu/official-level.json"
        printf '{"status":"INCOMPLETE"}\n' >"$cpu/$name/result.json"
        rc=0
        bash "$here/../../tools/bio_reference/retirement/control.sh" "$cli" "$projection" "$source" "$cpu" "$yosys" "$control" "$mode" "$name" "${mutation[@]}" >"$cpu/retirement.log" 2>&1 || rc=$?
        if ((rc)); then
            # Record a specific open obligation. A case that passed must still pass.
            result="$cpu/$name/result.json"
            status=ERROR
            if ((rc == 124)); then
                status=TIMEOUT
            else
                for verdict in FAIL UNSUPPORTED UNKNOWN; do
                    if grep -Fq "\"status\": \"$verdict\"" "$result"; then status=$verdict; break; fi
                done
            fi
            printf '{"L3":"%s"}\n' "$status" >"$cpu/official-level.json"
            case "$status" in
                UNSUPPORTED) grep -Fq '"reason": "memory write"' "$result" ;;
                UNKNOWN)
                    if grep -Fq 'No instruction boundary proved' "$result"; then
                        grep -Fq '"clocks": 40' "$result"
                    else
                        grep -Fq 'Write address varies within the admitted control-state cube' "$result"
                    fi ;;
                *) exit "$rc" ;;
            esac
            [[ "$status" == "$floor" || "$floor" == NOT_TESTED ]]
            continue
        fi
        shopt -s nullglob
        physical=("$input/published"/*.structural.v)
        [[ ${#physical[@]} == 1 ]]
        /usr/bin/time -f '%e %M %x' -o "$cpu/joined.tsv" "$joiner" "$cpu/$name" "$input/published" \
            "$input/program.dis" "$input/program.bin" "$cpu/joined" --yosys "$yosys" --physical "${physical[0]}" \
            --peripherals "$peripherals" --pin-proof "$input/pin-contract/result.json" >"$cpu/joined.log" 2>&1 || rc=$?
        if ((rc)); then
            status=ERROR
            if ((rc == 124)); then status=TIMEOUT; fi
            printf '{"L3":"%s","stage":"composition"}\n' "$status" >"$cpu/official-level.json"
            exit "$rc"
        fi
        grep -Fq '"L3": "PASS"' "$cpu/joined/result.json"
        printf '{"L3":"PASS"}\n' >"$cpu/official-level.json"
    done
done
