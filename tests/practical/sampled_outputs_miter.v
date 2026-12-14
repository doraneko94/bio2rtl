// The first active edge restarts both cores. Later restarts, sample enables
// and all 32 GPIO inputs are free, including simultaneous input transitions.
module compare(input clk, restart, sample_enable, input [31:0] sampled_gpio, output mismatch);
  reg started = 0;
  always @(posedge clk) started <= 1;
  wire reset = !started || restart;

  wire [31:0] original_data, original_oe, c_data, c_oe;
  reference original(.clk(clk), .restart(reset), .sample_enable(sample_enable),
                     .sampled_gpio(sampled_gpio), .pad_data(original_data), .pad_oe(original_oe));
  candidate from_c(.clk(clk), .restart(reset), .sample_enable(sample_enable),
                   .sampled_gpio(sampled_gpio), .pad_data(c_data), .pad_oe(c_oe));
  assign mismatch = started && ({original_data, original_oe} != {c_data, c_oe});
endmodule
