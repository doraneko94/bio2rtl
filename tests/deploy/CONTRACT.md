# Hackathon acceptance

The first firmware reads GPIO16 and drives GPIO18. After reset with TICK low,
the first eight rising edges must give 1,0,0,1,1,0,0,1. During pauses the
previous output and enable must hold. Check reset at arbitrary phases, bursts,
variable dwell and a short digital pulse. Physical pulse capture is measured
separately. Compare every driven bit and OE by induction, and require a wrong
output to fail. The 75% program is an additional input with a different update
rule. For I²C preserve the existing 0x42 address and four-register BIO fixture,
sample only settled pin levels with distinct external events separated in time,
and check START, STOP, ACK, release and payload. Each flow must distinguish
synthesis, routing, timing, packing and physical hardware results.
