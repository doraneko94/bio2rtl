# Boot premises and observed failures

## Instruction response at effective reset

The first open proof obligation is the transition from arbitrary four-core power-on state through host load, clock gating and restart into the core-zero registered-RAM cutpoint. The emitted datapath starts with the *projection* of the decoded prefix. The official core still has to execute the prefix. Comparing the two register files throughout reset would reject legitimate implementations.

The positive CPU proof uses `reset::prove` on the per-image sequential cone. Its source is pinned in [reset.rs](https://github.com/doraneko94/bio2rtl/blob/2734bbb6405e8e0be5ca313a4c7df60290a68b4a/tools/bio_reference/composition/reset.rs) and its monitor in [reset.v](https://github.com/doraneko94/bio2rtl/blob/2734bbb6405e8e0be5ca313a4c7df60290a68b4a/tools/bio_reference/composition/reset.v). The RAM response state includes a registered valid bit, a dead-cycle bit and the last data word. With an asserted hold and retained pending response, another effective reset can leave the response pending. The SAT solver produced a concrete counterexample to the assertion that three reset edges alone imply an idle bank. Clearing halt before the third consecutive common CPU/RAM reset edge establishes idle. Idle after the last reset gives the PC-zero closed cutpoint in the existing 12-step miter. Importing actual IMEM contents or observing the correct PC alone does not establish all fixed cube bits. The checker also runs the arbitrary-response and two-reset queries separately.

Across the 21 image/divider qualifications the largest individual reset queries contained 1,104,692–1,152,948 SAT variables and 2,936,470–3,063,870 clauses. The complete reset script used 89.76–155.58 seconds of Yosys user CPU per run and 658.61–882.54 MB reported resident memory. These values describe the CPU/response cone; no whole-SoC power-on search bound was established. [Per-image measurements](../../../io-timing/startup/results.json)

The small nonzero counter in [bias_tick.S](../../../../tests/timing/startup/bias_tick.S) reproduces the first failing obligation. The [solver sequence](entry.ys) uses the generated `entry.json` and `entry.v` in `deployment/timing/reset-entry/`. The [counterexample](retained-response.json) preserves the projected inputs and state. Run the startup qualification in the [reproduction guide](../../../io-timing/startup/README.md), then rerun `yosys -s entry.ys` in that directory. This is a counterexample in the reset cone. Whether a given host operation reaches that state requires the actual gated core, ungated RAM response and host transfer to be composed. Inactive cores are quiet in the stock finite run. General pin independence from their arbitrary power-on state remains a separate [open L4 obligation](../../../baseline/unused-core-startup.json).

Research question: can a reachable host/restart invariant guarantee that every actually enabled reset edge required by the response proof occurs, while also proving that stopped peers and pre-load memory cannot drive a pad or issue a write? The host transaction, bank and core have different enables. Counting external clock edges alone does not bound effective reset. Search terms include *clock-gated reset reachability*, *sequential assume-guarantee composition*, and *arbitrary power-up state refinement*.

## Order of host configuration

Starting before snapped I/O is installed exposes the unsnapped aggregation bank. With the nonzero counter seed, an initialization DATA write reaches the port at ACLK 33,128 and OE starts driving at 33,132, before the first functional snap. The divider-aligned design keeps the pins released. The first pin mismatch is reproducible by passing `--variant 2` to the startup replay. Increasing the post-start observation delay hides the discrepancy. The supported host contract installs snap selection first. On the dynamically driven test the same reordered host trace happens to agree because its boot banks are zero. This finite agreement does not establish a general reordered-host guarantee.

## Six historical images

The original comparison starts with the frozen Zig-generated listings, a complete core-zero bank, the original 1 MHz APB fixture and Q=256. The host configures both snapped banks and input synchronization, starts core zero and the fixture searches up to 512 half-clocks for a halt. The independent C oracle then checks 512 sample periods. Its half-clock zero is a different origin from the ACLK columns of the new restart campaign. All six original link images contain an immediate field decoded as a phantom x20 operand by the official implementation. The architectural instructions use a legal explicit write at the loop wait. There is no explicit x20 read in these six offending instructions. The frozen build pipeline did not clear the findings before accepting the images.

| Original | First erroneous operand PC | First Q=256 pin difference (half-clock) | Actual GPIO-read visits | Repair |
|---|---:|---:|---:|---|
| development/5 | 0x2c | 933 | 1 | Official immediate rewrite and relink |
| held-out/2 | 0x70 | 901 | 1 | Official immediate rewrite and relink |
| held-out/4 | 0x34 | 977 | 1 | Official immediate rewrite and relink |
| independent/3 | 0x20 | 939 | 0 | Same-address unconditional branch |
| independent/6 | 0x28 | 923 | 0 | Same-address unconditional branch |
| independent/7 | 0x38 | 969 | 1 | Official immediate rewrite and relink |

On independent/3 and /6 the first suspicious word is `0x0140006f` (JAL x0,+20). Both jumps land directly on the x20 write. The trace first finds the parked jump, then the loop wait without a completed GPIO read. Encoding the same destination as BEQ x0,x0,+20 changes one word, preserves register state and leaves all other PC addresses unchanged. The official linked-code scanner finds no remaining issues. The four immediate repairs use the existing official patcher and relocate branches. The original and repaired full-bank hashes, exact differences, machine listings and finite C comparisons are in [the six-image record](legacy/comparison.json). The historical 30/36 is retained.

Rebuild the entire original cohort and compare the repairs using the public evidence archive. Use `BIO_SIM`, `OBJ`, `BIO2RTL` and the tools from the reproduction guide.

```bash
D=build/legacy-startup
python3 tests/timing/startup/legacy.py "$BIO_SIM" "$D/cohort" \
    "$D/cohort/development/1/replay" "$D/repairs" --prepare "$BIO2RTL" "$OBJ"
```

The fixed archive provides the original executable and listing. The harness rebuilds the native C reference from each frozen suite and regenerates the full-bank image with the checked loader. Both variants use the same pin oracle and observation window. Board execution remains NOT_TESTED.
