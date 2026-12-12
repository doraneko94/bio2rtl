# Multiple GPIO observations

The cases and oracle were fixed on top of 47c715135c17369d6789da2cc80e7a948634f676 before changing the compiler. Each input integer drives pins 0 and 1. Each expected pair gives the DATA and OE of pin 16 after processing a frozen input. With snapped outputs this bank becomes visible on the following tick. Pull-ups and floating pins are external to the bank model.

| Case | External specification |
|---|---|
| paired_flags | Publish the exclusive OR of two status inputs from the same acquisition. |
| serial_parity | On each sampled rising clock, accumulate parity of the serial data bit. Hold parity on other samples. |
| two_epochs | Save bit 0 on the first tick of a pair. Compare it with bit 1 on the next tick. Hold output during acquisition. |
| open_reply | Start released. A request on bit 0 enables a low driver. Ignore further requests until bit 1 is sampled high on a later tick. Release and repeat. Either wait can continue indefinitely. |

Run `python3 tests/timing/multiple_gpio/freeze.py /path/to/bio-sim build/multiple-gpio/freeze` with the RISC-V binutils and bio-sim at 7e9c9615e1c900c7ddae1c4645a87078b217abc3. Compare vectors.json and the four program.dis files to the tracked files. The listing contains the complete linked machine words.

The supplemental feedback/readback image was added after implementing the controller. A request stages the OE of an open-drain output on pin 16. Reading the same pad after this staging write must still see the level acquired before the opening tick. Pin 17 publishes the observed value. The independent oracle in feedback/vectors.py resolves a pull-up against the previously published OE. This case is separate from the four precommitted cases.

Recreate the feedback vectors with `python3 tests/timing/multiple_gpio/feedback/vectors.py` and compare to feedback/readback.json. [Board, proof and official replay commands](../../../docs/io-timing/multiple-gpio/README.md) use the same IMEM image for all targets.

The supplemental gated_pair toggles a divider bit on each Quantum. It reads neither input on even transfers and reads both on odd transfers, where it publishes bit 0 XOR bit 1. Indexing the JSON input column from zero, the expected DATA is `(x ^ (x >> 1)) & 1` at even indices and the preceding DATA at odd indices. OE remains asserted for pin 16. Rebuild and check both supplemental listings using the same freeze.py command with `--supplemental` and compare its linked.json against feedback/linked.json.
