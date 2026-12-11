# An explicit x20 read makes forward progress depend on integer Quantum divider parity in the bio-sim APB harness

I expected a core waiting for Quantum to resume for each legal integer divider. I ran the stock APB simulator from bio-sim 7e9c9615e1c900c7ddae1c4645a87078b217abc3. With a legal read of x20, a GPIO mirror follows 31 injected input changes at Q=255 and 257. It follows zero at 254, 256 and 258 during the same 131,072 fclk cycles. Replacing the read with a read of x0 gives 31 at all five settings. The linked instruction streams pass the official post-link checker.

| Independent observation | 254 | 255 | 256 | 257 | 258 |
|---|---:|---:|---:|---:|---:|
| GPIO output transitions, explicit wait | 0 | 31 | 0 | 31 | 0 |
| Same, move the wait by one instruction | 0 | 31 | 0 | 31 | 0 |
| Same, insert an ALU instruction immediately after the wait | 0 | 31 | 0 | 31 | 0 |
| GPIO transitions, control | 31 | 31 | 31 | 31 | 31 |
| FIFO reply to 73, explicit wait | empty | 74 | empty | 74 | empty |
| FIFO reply to 73, control | 74 | 74 | 74 | 74 | 74 |

The [GPIO program](../../tests/spec/selection/explicit_wait.S) uses a write to x20 followed by an explicit read at PC 0x0c. The independent FIFO program reads a nonce, writes x20, reads x20, increments the nonce and publishes it. A returned nonce plus one identifies a completed transfer. [Runnable experiment](replay.py) · [Observations](observations.json)

The simulator uses the wrapper's registered local instruction RAM, unmodified core clock control, 350 MHz fclk, zero fractional divider, core 0 only. The harness asserts reset for 16 pclk rising edges, releases it for 16, loads the program through APB, sets SFR_CONFIG to zero, programs QDIV0 and starts with core and divider restart. The control and wait programs have identical length. Each budget covers at least 508 Quantum periods. The GPIO monitor sees output transitions independently of any hierarchical retirement signal.

An earlier internal observer saw 128, 0 and 128 GPIO operand edges at Q=255, 256 and 257. The requested PC/address at Q=256 was 0x10/0x10 with ready low and dead_cycle high on 507 enabled edges. Could the core release sample the same half of the local RAM handshake repeatedly? What progress guarantee should software rely on for an explicit x20 read? Which clocks should advance the local RAM ready bookkeeping while the processor waits? [Local memory handshake](https://github.com/baochip/bio-sim/blob/7e9c9615e1c900c7ddae1c4645a87078b217abc3/rtl/bio_bdma.sv#L1820) · [Official simulator](https://github.com/baochip/bio-sim/blob/7e9c9615e1c900c7ddae1c4645a87078b217abc3/sim/sim_main.cpp)

Dabao hardware is NOT_TESTED. The observations are finite and both observers use the published RTL model. Silicon clock gating, RAM macro timing, reset history and phase remain open. The four programs containing phantom operand fields have a separate compiler workaround and pass their own repaired-image tests.
