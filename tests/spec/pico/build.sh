#!/usr/bin/env bash
# Optional SDK measurement fixture. Python only reads the test report here.
set -euo pipefail
report=$(realpath "${1:?usage: build.sh REPORT_DIRECTORY pico|pico2 OUTPUT [CMake options...]}")
board=${2:?}
out=$(realpath -m "${3:?}")
shift 3
case "$board" in pico) part=RP2040;; pico2) part=RP2350A;; *) exit 2;; esac
fixture=$(dirname "$(realpath "$0")")
selection=$(python3 - "$report/report.json" "$part" <<'PY'
import json,sys,os
report=json.load(open(sys.argv[1]))
c=next(c for c in report['allocation']['configurations'] if
       c['devices']=={sys.argv[2]:1} and c.get('implementation')==os.environ.get('BENCH_METHOD','PWM sample strobe and full-speed PIO')
       and (not os.environ.get('BENCH_PARTITION') or c.get('partition_mode')==os.environ['BENCH_PARTITION'])
       and c.get('pico_sdk_startup_c') and not c['unassigned'])
timing=c['timing']
s=timing.get('settings')
if 'pwm_divider' in timing:
    print(c['pico_sdk_startup_c'],timing['pwm_divider'],timing['ticks_per_sample'])
    sys.exit(0)
if 'wcet_sys_ticks' in timing:
    # For bringing up the CPU backend use the associated project's sample
    # period if representable. Otherwise use an explicitly labeled bench rate.
    interval=report['functions']['evidence']['sample_contract']['sample_period_seconds']
    if interval is None:
        print('Bench-only 1 ksample/s; CPU deadline unqualified.',file=sys.stderr)
        counts=timing['clk_sys_hz']//1000
    else:
        count_hz=timing['clk_sys_hz']*int(interval['numerator'])
        assert count_hz%int(interval['denominator'])==0
        counts=count_hz//int(interval['denominator'])
    div=next(d for d in range(1,256) if counts%d==0 and 2<=counts//d<=65536)
    print(c['pico_sdk_startup_c'],div,counts//div)
    sys.exit(0)
if s is None:
    assert timing['uniform_period_match']=='PARAMETRIC'
    print('Using the fastest modeled integer setting for this bench test.',file=sys.stderr)
    print(c['pico_sdk_startup_c'],1,timing['period_counts_range'][0])
else:
    print(c['pico_sdk_startup_c'],s['DIV'],s['TOP']+1)
PY
)
read -r file divider counts <<< "$selection"
cmake -S "$fixture" -B "$out" -G Ninja -DPICO_BOARD="$board" \
    -DALLOCATION_C="$report/$file" -DSAMPLE_DIV="$divider" -DSAMPLE_COUNTS="$counts" "$@"
cmake --build "$out" --target measure --parallel 4
