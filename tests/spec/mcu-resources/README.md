# Frozen peripheral evaluation inputs

State and staged data start at zero. One input sample is taken per Quantum. Output bits start at GPIO16 with constant output enable. The previously staged output appears at the following publication. The independent reference, fixed stimuli and linked image digests are in this directory.

| Image | Sample transition |
|---|---|
| dual_meter | Count rising GPIO0 edges modulo 8. Independently total samples of high GPIO2 modulo 16. Publish both fields. |
| beacon_stamp | On rising GPIO1 store the old modulo-8 phase. Increment the phase. Publish the stored timestamp and whether the new phase is below two. |
| mailbox | GPIO2 stores the old five-bit shift bank XOR 17. Rising GPIO1 then shifts in GPIO0. Publish the stored bank. |
| dose_blend | With GPIO3 high add three times the low three input bits plus one modulo 64. Otherwise halve the unsigned state. Publish the result. |
