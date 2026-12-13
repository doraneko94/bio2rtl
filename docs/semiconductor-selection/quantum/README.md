# Quantum waits and phantom operands

The three frozen suites use Zig/LLVM 0.16.0 targeting RV32I, reserved BIO registers and a GNU no-relax link. The build path in [compile_bio](../../../tests/spec/generality/evaluate.py) goes directly from compiled object to linked machine image. It omits the assembly rewrite and post-link errata scan. The source programs are in [the fixed cover suites](../../../tests/spec/cover) and [the earlier decomposition suite](../../../tests/spec/decomposition). GNU RISC-V binutils 2.38 assembled the repaired images. This test preserves original listings and relocates original branch targets after instruction expansion.

| Frozen input | First phantom-rs2 PC | Original GPIO operand edges at Q=255 / 256 / 257 | After official main rewrite |
|---|---:|---:|---:|
| development/5 | 0x2c | 128 / 1 / 128 | 512 / 512 / 512 |
| held-out/2 | 0x70 | 295 / 1 / 290 | 512 / 512 / 512 |
| held-out/4 | 0x34 | 128 / 1 / 128 | 512 / 512 / 512 |
| independent/7 | 0x38 | 128 / 1 / 128 | 512 / 512 / 512 |

All runs use the existing 512-release observer on the four-core Verilated BIO. The independent C pin oracle at Q=256 fails on all four originals and passes on all four repaired binaries. The shared semantic frontend reports a retired-read boundary before repair and a Quantum-sampled transfer afterwards. The original program identities, input sets and startup results still apply to the original bytes. The reference C check uses the configured Q=256. The other Q settings are progress diagnostics.

The official main checker detects all four phantom-rs2 immediate fields. Its rewriter removes them. PR 9 also identifies a phantom rs1 event in three inputs at PCs 0x1c, 0x04 and 0x08 respectively. Its rewriter removes these additional findings. The PR 9 images also pass the finite Q=256 pin comparison. PRs 6 and 7 were merged on November 1, 2026. PR 9, baochip-1x issue 28 and xous-core PR 1035 were open at investigation. [Official main used](https://github.com/baochip/bio-sim/tree/7e9c9615e1c900c7ddae1c4645a87078b217abc3/sw) · [PR 6](https://github.com/baochip/bio-sim/pull/6) · [PR 7](https://github.com/baochip/bio-sim/pull/7) · [PR 9 revision](https://github.com/baochip/bio-sim/tree/f3ae9ad4e0ea464bc49dd27d9d85ff88b65bc832/sw) · [Issue 28](https://github.com/baochip/baochip-1x/issues/28) · [xous-core PR 1035](https://github.com/betrusted-io/xous-core/pull/1035)

The deliberate read and its write-only control both pass the two post-link checks. The write-only control reaches the GPIO operand on 512/512/512 enabled core edges. With the deliberate read the counts are 128/0/128. At Q=256 the observer sees PC 0x10 once. The repeated fetch at PC/address 0x10/0x10 samples ready=0 and dead_cycle=1 on 507 enabled edges. Visiting the read PC once does not imply that the GPIO operand retired. This reproduces a ready/release phase sensitivity independently of the four illegal operand-field encodings. Its applicability to silicon and to other memory configurations is unknown. The upstream checker changes already have PRs. The explicit-read reproduction is suitable for discussion with the RTL maintainers after a hardware or independent harness comparison. No upstream submission was made.

## Replay

Prepare the original frozen cohort, the existing pads.cpp Verilator observer and the compiled C probe libraries as described in the cover evaluation. Check out bio-sim at the revision above and fetch the pending revision as the local ref pr9. Run the following from the project root with paths to those developer artifacts.

```sh
python3 tests/spec/selection/quantum.py "$BIO_SIM" "$FROZEN_COHORT" "$PADS_REPLAY" "$BIO2RTL" build/quantum-study
```

[Observer, linker and source rewrite](../../../tests/spec/selection/quantum.py) · [Intentional wait](../../../tests/spec/selection/explicit_wait.S) · [Checks, machine digests and finite traces](results.json)

The separate explicit-wait experiment also reproduces the parity effect with the stock bio-sim JSON/APB harness. A host FIFO request with value 73 expects a fresh response of 74. All five controls progress. The wait variants progress at 255 and 257; 254, 256 and 258 have no response in the observation window. The research branch contains the exact programs, configuration generator, observations, a Japanese Dabao procedure and the unposted issue draft. [Official-simulator replay and hardware instructions](https://github.com/doraneko94/bio2rtl/tree/df4f96d505062769cc9d69fd3097364a3e63709c/research/quantum-wait) · [Rewritten four-input cohort](../repaired/README.md)
