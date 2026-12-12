# Frozen startup transactions

All three programs wait for a Quantum before their first GPIO read. GPIO data and output enables pass through the snapped output bank. A tick publishes the stage prepared before that tick. The stimulus starts with 13 to distinguish the first sample from idle zero.

| Case | State before the first read | Recurrence and outgoing stage |
|---|---|---|
| bias_tick | Count 5, DATA[19:16]=5, all four lanes enabled in staging | Add three plus GPIO0 modulo 16 on every sample, including idle. Publish the count. |
| commission | Value 2, first-sample flag set, all four lanes enabled in staging | On the first sample latch 8 plus GPIO[2:0]. On later samples increment modulo 16 when GPIO3 is high. |
| turn_port | DATA and OE zero | Stage GPIO[1:0] onto lanes 17:16. GPIO[3:2] independently selects which lanes drive. |

The host starts core zero with synchronized inputs and snapped inputs/outputs. The independent reference returns staged DATA and OE separately. The full listings include the machine words. Run `python3 tests/timing/startup/freeze.py BIO_SIM BUILD_DIR` to reassemble and repeat the official linked-image scan.
