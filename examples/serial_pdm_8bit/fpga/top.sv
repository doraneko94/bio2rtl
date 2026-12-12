// ECP5 board clock and power-up restart. GPIO synchronization and publication are in the generated core.
module top(input clk, DATA, SHIFT_CLK, LATCH, TICK, RESET_n, output led);
    reg restart = 1'b1;
    always @(posedge clk) restart <= 1'b0;
    wire [31:0] pads, oe;
    wire [31:0] inputs = {19'b0, TICK, RESET_n, 7'b0, LATCH, SHIFT_CLK, DATA, 1'b0};
    sampled_loop core(.reset(restart), .time_ref(clk), .gpio_sample(inputs), .data(pads), .oe(oe));
    assign led = pads[16] & oe[16];
endmodule
