# Clocked arithmetic tests

The three independent oracles in freeze.py specify modulo-2^32 state. Each enabled sample consumes GPIO[7:0] and stages the low 16 bits of the result on GPIO[31:16]. Publication uses the preceding stage. Restart initializes state and staged DATA to zero, with the high 16 output lanes enabled. Inputs may change on every intervening clock. The evaluation clock is 25 MHz with one sample per 16,384 clocks.

* scramble applies 127 rounds of multiply by five, addition of a periodic bias and XOR with the *old* value shifted right nine.
* alternator uses three different transforms in order over 81 steps.
* channels retains two independent words and combines one with the high bits of the other only for publication.

The fixed vectors include consecutive equal inputs, zero and all input bits set. Proofs must also cover arbitrary sampled input and prior reachable state.
