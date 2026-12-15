module bio_cut_step(input [639:0] old_and_input, output [607:0] next_state);
wire [31:0] n0 = 32'h00000000;
wire [31:0] n1 = 32'h00000001;
wire [31:0] n2 = old_and_input[608 +: 32];
wire [31:0] n3 = 32'h0000000e;
wire [31:0] n4 = n2 & n3;
wire [31:0] n5 = old_and_input[192 +: 32];
wire [31:0] n6 = 32'h00000006;
wire [31:0] n7 = n5 & n6;
wire [31:0] n8 = old_and_input[256 +: 32];
wire [31:0] n9 = 32'h000000ff;
wire [31:0] n10 = n8 & n9;
wire [31:0] n11 = old_and_input[288 +: 32];
wire [31:0] n12 = n11 & n9;
wire [31:0] n13 = 32'h0d8f0000;
wire [31:0] n14 = n4 & n3;
wire [31:0] n15 = n14 & n3;
wire [31:0] n16 = 32'h00000008;
wire [31:0] n17 = n15 & n16;
wire [31:0] n18 = n17 & n16;
wire [31:0] n19 = n18 != n0;
wire [31:0] n20 = n19 & n1;
wire [31:0] n21 = n20 == n0;
wire [31:0] n22 = n21 & n1;
wire [31:0] n23 = n7 ^ n15;
wire [31:0] n24 = n23 & n6;
wire [31:0] n25 = n24 & n7;
wire [31:0] n26 = 32'h00000002;
wire [31:0] n27 = n25 & n26;
wire [31:0] n28 = n27 & n26;
wire [31:0] n29 = n28 & n26;
wire [31:0] n30 = n29 == n0;
wire [31:0] n31 = n30 & n1;
wire [31:0] n32 = n22 && n31;
wire [31:0] n33 = n32 & n1;
wire [31:0] n34 = n31 == n0;
wire [31:0] n35 = n34 & n1;
wire [31:0] n36 = n22 && n35;
wire [31:0] n37 = n36 & n1;
wire [31:0] n38 = n10 + n1;
wire [31:0] n39 = n38 & n9;
wire [31:0] n40 = n39 & n9;
wire [31:0] n41 = n40 & n9;
wire [31:0] n42 = n37 ? n41 : n10;
wire [31:0] n43 = n42 & n9;
wire [31:0] n44 = n33 || n37;
wire [31:0] n45 = n44 & n1;
wire [31:0] n46 = n24 & n15;
wire [31:0] n47 = 32'h00000004;
wire [31:0] n48 = n46 & n47;
wire [31:0] n49 = n48 & n47;
wire [31:0] n50 = n49 & n47;
wire [31:0] n51 = n50 == n0;
wire [31:0] n52 = n51 & n1;
wire [31:0] n53 = n45 && n52;
wire [31:0] n54 = n53 & n1;
wire [31:0] n55 = n54 ? n43 : n0;
wire [31:0] n56 = n55 & n9;
wire [31:0] n57 = n54 ? n12 : n0;
wire [31:0] n58 = n57 & n9;
wire [31:0] n59 = n52 == n0;
wire [31:0] n60 = n59 & n1;
wire [31:0] n61 = n45 && n60;
wire [31:0] n62 = n61 & n1;
wire [31:0] n63 = n62 ? n43 : n56;
wire [31:0] n64 = n63 & n9;
wire [31:0] n65 = n62 ? n43 : n58;
wire [31:0] n66 = n65 & n9;
wire [31:0] n67 = 32'h0000000f;
wire [31:0] n68 = n66 & n67;
wire [31:0] n69 = n68 & n67;
wire [31:0] n70 = 32'h00000010;
wire [31:0] n71 = n69 << n70[4:0];
wire [31:0] n72 = 32'h000f0000;
wire [31:0] n73 = n71 & n72;
wire [31:0] n74 = 32'h000000c0;
wire [31:0] n75 = n66 & n74;
wire [31:0] n76 = n75 & n74;
wire [31:0] n77 = 32'h00000013;
wire [31:0] n78 = n76 << n77[4:0];
wire [31:0] n79 = 32'h06000000;
wire [31:0] n80 = n78 & n79;
wire [31:0] n81 = n80 + n80;
wire [31:0] n82 = n81 & n13;
wire [31:0] n83 = 32'h00000030;
wire [31:0] n84 = n66 & n83;
wire [31:0] n85 = n84 & n83;
wire [31:0] n86 = n85 << n77[4:0];
wire [31:0] n87 = 32'h01800000;
wire [31:0] n88 = n86 & n87;
wire [31:0] n89 = n73 | n88;
wire [31:0] n90 = 32'h018f0000;
wire [31:0] n91 = n89 & n90;
wire [31:0] n92 = n91 | n82;
wire [31:0] n93 = n92 & n13;
wire [31:0] n94 = n93 & n13;
wire [31:0] n95 = n94 & n13;
wire [31:0] n96 = n95 & n13;
wire [31:0] n97 = old_and_input[512 +: 32];
wire [31:0] n98 = old_and_input[544 +: 32];
// word-cut 0 n0
// word-cut 1 n1
// word-cut 2 n4
// word-cut 8 n7
// word-cut 10 n10
// word-cut 11 n12
// word-cut 19 n13
// word-cut 20 n13
// word-cut 21 n3
// word-cut 22 n15
// word-cut 23 n16
// word-cut 24 n18
// word-cut 25 n20
// word-cut 26 n22
// word-cut 27 n24
// word-cut 28 n27
// word-cut 29 n26
// word-cut 30 n29
// word-cut 31 n31
// word-cut 32 n33
// word-cut 33 n35
// word-cut 34 n37
// word-cut 35 n39
// word-cut 36 n9
// word-cut 37 n41
// word-cut 38 n43
// word-cut 39 n45
// word-cut 40 n48
// word-cut 41 n47
// word-cut 42 n50
// word-cut 43 n52
// word-cut 44 n54
// word-cut 45 n56
// word-cut 46 n58
// word-cut 50 n60
// word-cut 51 n62
// word-cut 52 n64
// word-cut 53 n66
// word-cut 57 n67
// word-cut 58 n69
// word-cut 59 n70
// word-cut 60 n73
// word-cut 61 n74
// word-cut 62 n76
// word-cut 63 n77
// word-cut 64 n80
// word-cut 65 n82
// word-cut 66 n83
// word-cut 67 n85
// word-cut 68 n88
// word-cut 69 n91
// word-cut 70 n93
// word-cut 72 n95
// word-cut 74 n0
// word-cut 75 n96
assign next_state[0 +: 32] = 32'b0;
assign next_state[32 +: 32] = 32'b0;
assign next_state[64 +: 32] = 32'b0;
assign next_state[96 +: 32] = 32'b0;
assign next_state[128 +: 32] = 32'b0;
assign next_state[160 +: 32] = 32'b0;
assign next_state[192 +: 32] = n15;
assign next_state[224 +: 32] = 32'b0;
assign next_state[256 +: 32] = n64;
assign next_state[288 +: 32] = n66;
assign next_state[320 +: 32] = 32'b0;
assign next_state[352 +: 32] = 32'b0;
assign next_state[384 +: 32] = 32'b0;
assign next_state[416 +: 32] = 32'b0;
assign next_state[448 +: 32] = 32'b0;
assign next_state[480 +: 32] = 32'b0;
assign next_state[512 +: 32] = n96;
assign next_state[544 +: 32] = n13;
assign next_state[576 +: 32] = 32'b0;
endmodule
module bio_sampled(input clk, restart, sample_enable, input [31:0] sampled_gpio, output reg [31:0] pad_data, pad_oe);
reg [607:0] state; wire [607:0] next_state;
bio_cut_step evaluate({sampled_gpio,state},next_state);
always @(posedge clk) begin
  if (restart) begin
    state[192 +: 32] <= 32'h00000002;
    state[256 +: 32] <= 32'h00000000;
    state[288 +: 32] <= 32'h00000000;
    state[512 +: 32] <= 32'h00000000;
    state[544 +: 32] <= 32'h0d8f0000;
    pad_data <= 32'h00000000;
    pad_oe <= 32'h0d8f0000;
  end else if (sample_enable) begin
    pad_data <= state[512 +: 32];
    pad_oe <= state[544 +: 32];
    state <= next_state;
  end
end
endmodule
module counter(
    input wire clk,
    input wire CAPTURE,
    input wire COUNT,
    input wire RESET,
    output wire [7:0] led
);
wire [31:0] bio$raw = {1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, RESET, CAPTURE, COUNT, 1'b0};
reg bio$start = 1'b1;
always @(posedge clk) bio$start <= 1'b0;
(* ASYNC_REG="TRUE" *) reg [31:0] bio$meta, bio$samples;
always @(posedge clk) begin bio$meta <= bio$raw; bio$samples <= bio$meta; end
reg [8:0] bio$phase; wire bio$tick = bio$phase == 9'd499;
always @(posedge clk) if (bio$start || bio$tick) bio$phase <= 0; else bio$phase <= bio$phase + 1'b1;
wire [31:0] bio$data, bio$oe;
bio_sampled bio$core(.clk(clk), .restart(bio$start), .sample_enable(bio$tick), .sampled_gpio(bio$samples), .pad_data(bio$data), .pad_oe(bio$oe));
assign led[0] = !bio$start & bio$data[16] & bio$oe[16];
assign led[1] = !bio$start & bio$data[17] & bio$oe[17];
assign led[2] = !bio$start & bio$data[18] & bio$oe[18];
assign led[3] = !bio$start & bio$data[19] & bio$oe[19];
assign led[4] = !bio$start & bio$data[23] & bio$oe[23];
assign led[5] = !bio$start & bio$data[24] & bio$oe[24];
assign led[6] = !bio$start & bio$data[26] & bio$oe[26];
assign led[7] = !bio$start & bio$data[27] & bio$oe[27];
endmodule
