module bio_cut_step(input [639:0] old_and_input, output [607:0] next_state);
wire [31:0] n0 = 32'h00000000;
wire [31:0] n1 = 32'h00000001;
wire [31:0] n2 = old_and_input[608 +: 32];
wire [31:0] n3 = 32'h000001f9;
wire [31:0] n4 = n2 & n3;
wire [31:0] n5 = old_and_input[320 +: 32];
wire [31:0] n6 = 32'h0000003f;
wire [31:0] n7 = n5 & n6;
wire [31:0] n8 = old_and_input[384 +: 32];
wire [31:0] n9 = n8 & n1;
wire [31:0] n10 = 32'h003f0000;
wire [31:0] n11 = n4 & n1;
wire [31:0] n12 = n11 & n1;
wire [31:0] n13 = n12 < n1;
wire [31:0] n14 = n13 & n1;
wire [31:0] n15 = n9 & n14;
wire [31:0] n16 = n15 & n1;
wire [31:0] n17 = n16 == n0;
wire [31:0] n18 = n17 & n1;
wire [31:0] n19 = n18 == n0;
wire [31:0] n20 = n19 & n1;
wire [31:0] n21 = 32'h00000017;
wire [31:0] n22 = n4 << n21[4:0];
wire [31:0] n23 = 32'hfc000000;
wire [31:0] n24 = n22 & n23;
wire [31:0] n25 = 32'h0000001a;
wire [31:0] n26 = n24 >> n25[4:0];
wire [31:0] n27 = n26 & n6;
wire [31:0] n28 = n20 ? n27 : n7;
wire [31:0] n29 = n28 & n6;
wire [31:0] n30 = 32'h00000010;
wire [31:0] n31 = n29 << n30[4:0];
wire [31:0] n32 = n31 & n10;
wire [31:0] n33 = n32 & n10;
wire [31:0] n34 = n33 & n10;
wire [31:0] n35 = n34 & n10;
wire [31:0] n36 = n20 ? n27 : n5;
wire [31:0] n37 = old_and_input[512 +: 32];
wire [31:0] n38 = old_and_input[544 +: 32];
assign next_state[0 +: 32] = 32'b0;
assign next_state[32 +: 32] = 32'b0;
assign next_state[64 +: 32] = 32'b0;
assign next_state[96 +: 32] = 32'b0;
assign next_state[128 +: 32] = 32'b0;
assign next_state[160 +: 32] = 32'b0;
assign next_state[192 +: 32] = 32'b0;
assign next_state[224 +: 32] = 32'b0;
assign next_state[256 +: 32] = 32'b0;
assign next_state[288 +: 32] = 32'b0;
assign next_state[320 +: 32] = n36;
assign next_state[352 +: 32] = 32'b0;
assign next_state[384 +: 32] = n4;
assign next_state[416 +: 32] = 32'b0;
assign next_state[448 +: 32] = 32'b0;
assign next_state[480 +: 32] = 32'b0;
assign next_state[512 +: 32] = n35;
assign next_state[544 +: 32] = n10;
assign next_state[576 +: 32] = 32'b0;
endmodule
module bio_sampled(input clk, restart, sample_enable, input [31:0] sampled_gpio, output reg [31:0] pad_data, pad_oe);
reg [607:0] state; wire [607:0] next_state;
bio_cut_step evaluate({sampled_gpio,state},next_state);
always @(posedge clk) begin
  if (restart) begin
    state[320 +: 32] <= 32'h00000000;
    state[384 +: 32] <= 32'h00000000;
    state[512 +: 32] <= 32'h00000000;
    state[544 +: 32] <= 32'h003f0000;
    pad_data <= 32'h00000000;
    pad_oe <= 32'h003f0000;
  end else if (sample_enable) begin
    pad_data <= state[512 +: 32];
    pad_oe <= state[544 +: 32];
    state <= next_state;
  end
end
endmodule
