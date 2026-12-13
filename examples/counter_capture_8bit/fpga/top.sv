// ULX3S v3.0.8/v3.1.8. All functional state is in the generated bio_sampled.
module top(input clk, COUNT, CAPTURE, RESET, output [7:0] led);
    reg [2:0] sync1 = 3'b001, sync2 = 3'b001;
    reg [10:0] divider = 0;
    reg start = 1;
    always @(posedge clk) begin
        sync1 <= {RESET, CAPTURE, COUNT};
        sync2 <= sync1;
        divider <= divider == 1249 ? 0 : divider + 1'b1;
        start <= 0;
    end
    wire [31:0] data, oe;
    bio_sampled core(.clk(clk), .restart(start), .sample_enable(divider == 1249),
        .sampled_gpio({28'b0, sync2, 1'b0}), .pad_data(data), .pad_oe(oe));
    assign led = {data[27:26], data[24:23], data[19:16]} & {oe[27:26], oe[24:23], oe[19:16]};
endmodule
