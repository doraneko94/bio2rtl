# Performance demonstration contracts

The arithmetic designs sample an unsigned eight-bit input bus, TICK and active-low RESET. A sampled reset clears all functional state and updates the input history. On a sampled rising TICK the PDM emits the carry of the previous residue plus LEVEL and keeps the low byte. The integrator accumulates DELTA with an unsigned ceiling of 255. Both hold their outputs between updates.

The mailbox has three independent bytes. An RX rising edge shifts RX_DATA into the low bit. A COMMIT rising edge stores the previous receive byte. With LOAD_TX_n low the transmit byte captures the previous committed byte, otherwise TX rising shifts left with zero fill. TX_DATA presents bit seven before the next TX rising edge. RX and TX may advance together. Separate COMMIT from RX and from the LOAD interval for the physical comparison. Before observing the mailbox, shift eight zeros, commit and load. No initial value of the physical storage register is required.

The common physical stimulus changes the data away from active clock edges, leaves reset asserted over a sample and observes after settling. Start with a 10 ms minimum at each drive level. The raw sample vectors and independent reference in this directory fix expected logical outputs before component selection.

[組立・全ピン・操作・性能・実行コマンド](../../docs/performance/README.md) · [全デモのRTLとビットストリーム](../../docs/performance/hardware/) · [公式I²Cとの比較](../../docs/performance/i2c/README.md)
