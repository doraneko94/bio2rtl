module bio_cut_step(input [639:0] old_and_input, output [607:0] next_state);
wire [31:0] n0 = 32'h00000000;
wire [31:0] n1 = 32'h00000001;
wire [31:0] n2 = old_and_input[608 +: 32];
wire [31:0] n3 = 32'h00000003;
wire [31:0] n4 = n2 & n3;
wire [31:0] n5 = old_and_input[224 +: 32];
wire [31:0] n6 = n5 & n1;
wire [31:0] n7 = old_and_input[256 +: 32];
wire [31:0] n8 = 32'h00000fff;
wire [31:0] n9 = n7 & n8;
wire [31:0] n10 = 32'h0fff0000;
wire [31:0] n11 = n4 & n3;
wire [31:0] n12 = n11 & n3;
wire [31:0] n13 = n6 ^ n12;
wire [31:0] n14 = n13 & n1;
wire [31:0] n15 = n14 & n12;
wire [31:0] n16 = n15 & n1;
wire [31:0] n17 = n16 & n1;
wire [31:0] n18 = n17 & n1;
wire [31:0] n19 = n18 == n0;
wire [31:0] n20 = n19 & n1;
wire [31:0] n21 = n20 == n0;
wire [31:0] n22 = n21 & n1;
wire [31:0] n23 = 32'h00000002;
wire [31:0] n24 = n12 & n23;
wire [31:0] n25 = n24 & n23;
wire [31:0] n26 = n25 == n0;
wire [31:0] n27 = n26 & n1;
wire [31:0] n28 = n22 && n27;
wire [31:0] n29 = n28 & n1;
wire [31:0] n30 = n27 == n0;
wire [31:0] n31 = n30 & n1;
wire [31:0] n32 = n22 && n31;
wire [31:0] n33 = n32 & n1;
wire [31:0] n34 = n9 + n1;
wire [31:0] n35 = n34 & n8;
wire [31:0] n36 = n9 + n8;
wire [31:0] n37 = n36 & n8;
wire [31:0] n38 = n33 ? n37 : n35;
wire [31:0] n39 = n38 & n8;
wire [31:0] n40 = n29 || n33;
wire [31:0] n41 = n40 & n1;
wire [31:0] n42 = 32'h0000000a;
wire [31:0] n43 = n39 << n42[4:0];
wire [31:0] n44 = 32'h003ffc00;
wire [31:0] n45 = n43 & n44;
wire [31:0] n46 = n45 << n42[4:0];
wire [31:0] n47 = 32'hfff00000;
wire [31:0] n48 = n46 & n47;
wire [31:0] n49 = n48 >> n42[4:0];
wire [31:0] n50 = n49 & n44;
wire [31:0] n51 = n50 >> n42[4:0];
wire [31:0] n52 = n51 & n8;
wire [31:0] n53 = n41 ? n52 : n9;
wire [31:0] n54 = n53 & n8;
wire [31:0] n55 = 32'h00000008;
wire [31:0] n56 = n54 << n55[4:0];
wire [31:0] n57 = 32'h000fff00;
wire [31:0] n58 = n56 & n57;
wire [31:0] n59 = n58 << n55[4:0];
wire [31:0] n60 = n59 & n10;
wire [31:0] n61 = n60 & n10;
wire [31:0] n62 = n61 & n10;
wire [31:0] n63 = n62 & n10;
wire [31:0] n64 = n41 ? n52 : n7;
wire [31:0] n65 = old_and_input[512 +: 32];
wire [31:0] n66 = old_and_input[544 +: 32];
// word-cut 0 n0
// word-cut 1 n1
// word-cut 2 n4
// word-cut 9 n6
// word-cut 10 n9
// word-cut 19 n10
// word-cut 20 n10
// word-cut 21 n3
// word-cut 22 n12
// word-cut 23 n14
// word-cut 24 n16
// word-cut 25 n18
// word-cut 26 n20
// word-cut 27 n22
// word-cut 28 n23
// word-cut 29 n25
// word-cut 30 n27
// word-cut 31 n29
// word-cut 32 n31
// word-cut 33 n33
// word-cut 34 n35
// word-cut 35 n8
// word-cut 36 n37
// word-cut 37 n39
// word-cut 38 n41
// word-cut 39 n42
// word-cut 40 n45
// word-cut 41 n48
// word-cut 42 n50
// word-cut 43 n52
// word-cut 44 n54
// word-cut 47 n55
// word-cut 48 n58
// word-cut 49 n60
// word-cut 50 n62
// word-cut 52 n0
// word-cut 53 n63
assign next_state[0 +: 32] = 32'b0;
assign next_state[32 +: 32] = 32'b0;
assign next_state[64 +: 32] = 32'b0;
assign next_state[96 +: 32] = 32'b0;
assign next_state[128 +: 32] = 32'b0;
assign next_state[160 +: 32] = 32'b0;
assign next_state[192 +: 32] = 32'b0;
assign next_state[224 +: 32] = n12;
assign next_state[256 +: 32] = n64;
assign next_state[288 +: 32] = 32'b0;
assign next_state[320 +: 32] = 32'b0;
assign next_state[352 +: 32] = 32'b0;
assign next_state[384 +: 32] = 32'b0;
assign next_state[416 +: 32] = 32'b0;
assign next_state[448 +: 32] = 32'b0;
assign next_state[480 +: 32] = 32'b0;
assign next_state[512 +: 32] = n63;
assign next_state[544 +: 32] = n10;
assign next_state[576 +: 32] = 32'b0;
endmodule
module bio_sampled(input clk, restart, sample_enable, input [31:0] sampled_gpio, output reg [31:0] pad_data, pad_oe);
reg [607:0] state; wire [607:0] next_state;
bio_cut_step evaluate({sampled_gpio,state},next_state);
always @(posedge clk) begin
  if (restart) begin
    state[224 +: 32] <= 32'h00000000;
    state[256 +: 32] <= 32'h00000000;
    state[512 +: 32] <= 32'h00000000;
    state[544 +: 32] <= 32'h0fff0000;
    pad_data <= 32'h00000000;
    pad_oe <= 32'h0fff0000;
  end else if (sample_enable) begin
    pad_data <= state[512 +: 32];
    pad_oe <= state[544 +: 32];
    state <= next_state;
  end
end
endmodule
