# Frozen phase-source acceptance inputs

Output lanes start at GPIO16. Each Quantum acquisition stages the result for the next publication. State and staging start at zero with constant output direction. The frozen vectors include long holds, simultaneous requests and deterministic random changes.

|Input|Sample update|
|---|---|
|bin_adjust|Five-bit position. GPIO3 loads 21 with priority. Otherwise add GPIO2 and subtract GPIO0 modulo 32.|
|wire_tap|GPIO0 copies the old four-bit shift word to a holding register. GPIO3 then shifts GPIO2 into the low end. Publish the holding register.|
|intermittent|Publish one after seven consecutive high GPIO1 samples and zero after seven low samples. Preserve the prior output on mixed histories.|
|run_record|Count consecutive GPIO0 highs up to 31. On a low with GPIO3 set, record the count before clearing. Otherwise retain the previous record.|
