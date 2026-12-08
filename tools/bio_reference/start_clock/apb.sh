#!/usr/bin/env bash
# Rebuild the pinned gate and CPU lemmas before composing with the APB path.
set -euo pipefail
rtl=$(realpath "$1/rtl")
out=$(realpath -m "$3")
yosys=$(realpath "$(command -v "$4")")
fixture=$(dirname "$(realpath "$0")")
mkdir -p "$out"
echo '{"status":"INCOMPLETE"}' >"$out/apb-result.json"
bash "$fixture/check.sh" "$1" "$2" "$out" "$yosys"
cd "$out"
cd "$rtl"
sha256sum -c <<'HASH'
40c0e91f5d55050c6f029da52b155959560bb1b4268b9bd7f7a63bb85b8d2ecd  bio_bdma.sv
bad4330c3d0f62c2f35b7d829e8d350b5fe7fb9cff2902c900fa26542299fd56  lib/apb_sfr.sv
1f19fd8d2ac098d7ced4166f166693d06d974ad01dbac0fa0869be1633ecab02  lib/template.sv
2c702307d94625c1cfe30b395c2a6bd19987f0831e51f61a2d198dee0bf473f4  lib/cdc_level_to_pulse.sv
0a94526951d44d460d1338f6de53b06420df17b6bdd1093f39f1a1460784cc2f  lib/cdc_blinded.v
HASH
cd "$out"
cp "$rtl/lib/"{template.sv,cdc_blinded.v,cdc_level_to_pulse.sv} "$fixture/apb.sv" .
sed -n '333p;339p;342p' "$rtl/lib/apb_sfr.sv" | sed 's/apbslave\.//g' >register_write.svh
cp register_write.svh ctrl_write.svh
ports='.pclk(pclk),.resetn(resetn),.psel(psel),.penable(penable),.pwrite(pwrite),.sfrlock(sfrlock),.paddr(paddr),.pwdata(pwdata)'
sed -n '534,535p;538,541p' "$rtl/bio_bdma.sv" | sed -e 's/apb_cr/clock_config/' -e "s/\.prdata32(),\.\*/$ports/" >clock_config.svh
sed -n '/assign apbwr = .*sfrsel;/p' "$rtl/lib/apb_sfr.sv" | tail -1 | sed 's/apbwr/sfrapbwr/;s/apbslave\.//g;s/sfrsel;/sfrsel[0];/' >>ctrl_write.svh
sed -n '2362,2376p;2407p' "$rtl/bio_bdma.sv" >>ctrl_write.svh
sed -n '565,566p' "$rtl/bio_bdma.sv" >crossing.svh
cat >apb.ys <<'END'
read_verilog -sv -DSIM icg.v cdc_blinded.v cdc_level_to_pulse.sv pio_divider.v start.sv apb.sv
hierarchy -check -top apb_start
proc
flatten
clk2fflogic
opt
check -assert
END
# The official 1 MHz Sim uses eight FCLK per PCLK. Change host pins just
# after PCLK's sampling edge. The input contains a monitor-only enable bit.
end=609
printf 'sat -seq %d ' "$end" >>apb.ys
for ((t=1;t<=end;t++)); do
    f=$(((t-1)%2)); p=$((((t-1)/8)%2))
    resetn=$((t>=250)); sel=$((t>=522 && t<554)); access=$((t>=538 && t<554))
    watch=$((t>=522))
    drive=$((32*f+16*p+8*resetn+4*sel+2*access+watch))
    printf '%s ' "-set-at $t host $drive" >>apb.ys
done
echo "-prove-skip $((end-1)) -prove saw_reset 1 -prove run_after_reset 1 -prove owner_at_or_before_reset 1 -prove owner_at_or_before_advance 1 -prove no_run_command 1 -prove restart_cleared 1 -verify" >>apb.ys
/usr/bin/time -f '%e %M %x' -o apb.tsv timeout 180 prlimit --as=4294967296 -- "$yosys" -Q -s apb.ys >apb.log
# The public chip reset starts with arbitrary controller and clock-cell state.
# Check all later half edges before the host command, through release of reset.
sed '/^sat /d' apb.ys >disabled-reset.ys
printf 'sat -seq 521 ' >>disabled-reset.ys
for ((t=1;t<=521;t++)); do
    f=$(((t-1)%2)); p=$((((t-1)/8)%2)); resetn=$((t>=250))
    printf '%s ' "-set-at $t host $((32*f+16*p+8*resetn))" >>disabled-reset.ys
done
echo '-prove-skip 32 -prove core_parked 1 -prove internal_undivided 1 -verify' >>disabled-reset.ys
/usr/bin/time -f '%e %M %x' -o disabled-reset.tsv timeout 180 prlimit --as=4294967296 -- "$yosys" -Q -s disabled-reset.ys >disabled-reset.log
echo '{"status":"PASS","observations":[33,521],"reset_release_observation":250,"first_host_command":522,"scope":"For every initial state of the SFR, CDC and clock-gate cone, the core enable, gate enable and core clock are all low throughout this suffix of chip reset and idle, including chip reset release. The clock source and divider register select internal undivided operation. Only earlier clock edges could have reset the synchronous CPU before the first command; physical power-on CPU values are not determined by this result."}' >disabled-reset.json
# Distinguish a delivered reset from two stronger ordering claims. The cut
# admits unconstrained resource and raw Quantum strobes outside reset.
for check in ran_before_reset repeated_reset; do
    expected=0
    if [[ $check == repeated_reset ]]; then expected=1; fi
    sed "s/-prove saw_reset 1 .* -verify/-prove $check $expected -falsify/" apb.ys >"order-$check.ys"
    /usr/bin/time -f '%e %M %x' -o "order-$check.tsv" timeout 180 "$yosys" -Q -s "order-$check.ys" >"order-$check.log"
    grep -Fq 'model found: FAIL' "order-$check.log"
done
# A separate host contract leaves the running undivided timebase alone.
# Use the same clock phases, reset, transfer and unconstrained resource inputs.
sed -e 's/hierarchy -check -top apb_start/hierarchy -check -top apb_start -chparam RESTART_DIVIDER 0/' \
    -e 's/-prove saw_reset 1 .* -verify/-prove internal_undivided 1 -prove saw_reset 1 -prove repeated_reset 1 -prove run_after_reset 1 -prove no_run_command 1 -prove restart_cleared 1 -verify/' \
    apb.ys >retain-divider.ys
/usr/bin/time -f '%e %M %x' -o retain-divider.tsv timeout 180 prlimit --as=4294967296 -- "$yosys" -Q -s retain-divider.ys >retain-divider.log
sed 's/-prove internal_undivided 1 .* -verify/-prove ran_before_reset 0 -falsify/' retain-divider.ys >retain-first.ys
/usr/bin/time -f '%e %M %x' -o retain-first.tsv timeout 180 prlimit --as=4294967296 -- "$yosys" -Q -s retain-first.ys >retain-first.log
echo '{"status":"PASS","observed":"At least two consecutive reset-qualified rising core edges after the public command, and core enabled with reset released at the final observation.","first_advancing_edge_already_in_reset":"FAIL in clock cone","command":"Enable and restart core 0 while retaining its internal undivided Quantum divider. Peer bits arbitrary, including all zero (0x011).","scope":"Same chip reset, PCLK/FCLK ratio 1:8, APB setup/access, normal clock gates and test overrides as the separate 0x111 contract. Does not ensure RAM preservation before the first effective reset, inactive-core safety, or initialized response data."}' >retain-divider.json
# With no submitted APB operation the command CDC drains independently of
# the peer cores and the host data. Check one complete PCLK at every phase
# after the drain. Every later window is covered since entry flops are free.
sed '/^sat /d' apb.ys >silent.ys
printf 'sat -seq 80 ' >>silent.ys
for ((t=1;t<=80;t++)); do
    f=$(((t-1)%2)); p=$((((t-1)/8)%2))
    printf '%s ' "-set-at $t host $((32*f+16*p+8))" >>silent.ys
done
echo '-prove-skip 64 -prove no_run_command 1 -verify' >>silent.ys
/usr/bin/time -f '%e %M %x' -o silent.tsv timeout 120 "$yosys" -Q -s silent.ys >silent.log
echo '{"status":"PASS","host_idle_suffix":"After the APB command and its restart bits drain, no new run command occurs in a continuing idle period (every phase of PCLK checked). Under no further commands disabled banks keep enable zero and their clock gates closed.","stronger_claims_in_clock_cone":{"first_core_edge_is_reset":"FAIL","two_consecutive_reset_edges":"FAIL"},"ownership":"At least one ACLK samples CPU ownership at or before the first advancing core edge and the first reset-qualified edge after the start command. Synchronous CPU reset clears mem_valid after its effective edge.","scope":"From unknown SFR, CDC, enable and gate flops, an APB start with core-0 enable/restart/divider restart (other core fields free, includes 0x111 and 0xfff) after chip reset delivers at least one effective CPU reset rising edge and later leaves enable asserted and reset released. One symmetric bank, ratio 8, internal undivided Quantum, unconstrained FIFO status and raw Quantum. No claim for read-response state, other clock ratios or hardware timing."}' >apb-result.json

# The same APB transaction writes all four enable bits. Check each actual
# nonselected bank, with its own divider SFR, from before the command until
# the end of the CDC/restart tail. The caller owns all four banks.
for peer in 1 2 3; do
    sed -e "s/-chparam RESTART_DIVIDER 0/-chparam RESTART_DIVIDER 0 -chparam BANK $peer/" \
        -e 's/-prove-skip 608 .*/-set other_command 0 -prove-skip 32 -prove core_parked 1 -verify/' retain-divider.ys >"peer-$peer.ys"
    grep -Fq -- '-set other_command 0 -prove-skip 32' "peer-$peer.ys"
    /usr/bin/time -f '%e %M %x' -o "peer-$peer.tsv" timeout 180 "$yosys" -Q -s "peer-$peer.ys" >"peer-$peer.log"
done
echo '{"command":"0x011","register_offset":0,"selected_core":0,"banks_proved_disabled":[1,2,3],"observations":[33,609],"clock_ratio_fclk_to_pclk":8,"scope":"No peer core clock or CPU ownership during this reset, command and CDC suffix. Quiet frozen strobes require a separately initialized peer. Cold CPU state and RAM response hold remain open."}' >retained-divider-peers.json
