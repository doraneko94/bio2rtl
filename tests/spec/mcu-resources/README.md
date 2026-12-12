# Frozen peripheral evaluation inputs

State and staged data start at zero. One input sample is taken per Quantum. Output bits start at GPIO16 with constant output enable. The previously staged output appears at the following publication. The independent reference, fixed stimuli and linked image digests are in this directory.

| Image | Sample transition |
|---|---|
| dual_meter | Count rising GPIO0 edges modulo 8. Independently total samples of high GPIO2 modulo 16. Publish both fields. |
| beacon_stamp | On rising GPIO1 store the old modulo-8 phase. Increment the phase. Publish the stored timestamp and whether the new phase is below two. |
| mailbox | GPIO2 stores the old five-bit shift bank XOR 17. Rising GPIO1 then shifts in GPIO0. Publish the stored bank. |
| dose_blend | With GPIO3 high add three times the low three input bits plus one modulo 64. Otherwise halve the unsigned state. Publish the result. |

## Post-implementation holdout

The four primary images preceded the allocator changes. The periodic/capture report was inspected during integration. Four further programs under `blind/` freeze a second oracle and stimuli after the production commit. Product selection was first run on these images after their freeze.

| Image | External transition, with zero initial state |
|---|---|
| cross_counts | Count rising input 1 modulo 8. On a falling input 0 with input 2 high, advance an independent modulo-16 count by three. |
| phase_window | Advance phase modulo 16. On a falling input 0 store the advanced phase. Publish the stored phase and a high window for phases four through seven. |
| framed_bank | On rising input 2 copy the old four-bit bank to output storage. On rising input 1 shift the bank right and place input 0 at its top. |
| residue | Input 3 selects either five times the stored word plus the low three inputs, modulo 32, or inversion of the low three state bits. |

Each output uses the same once-per-Quantum staged publication convention as the four primary programs.
