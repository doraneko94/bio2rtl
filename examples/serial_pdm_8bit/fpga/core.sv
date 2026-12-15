module bio_cut_step(input [639:0] old_and_input, output [607:0] next_state);
wire [31:0] n0 = 32'h00000000;
wire [31:0] n1 = 32'h00000001;
wire [31:0] n2 = old_and_input[608 +: 32];
wire [31:0] n3 = 32'h0000180e;
wire [31:0] n4 = n2 & n3;
wire [31:0] n5 = old_and_input[192 +: 32];
wire [31:0] n6 = 32'h0000100c;
wire [31:0] n7 = n5 & n6;
wire [31:0] n8 = old_and_input[256 +: 32];
wire [31:0] n9 = 32'h000000ff;
wire [31:0] n10 = n8 & n9;
wire [31:0] n11 = old_and_input[288 +: 32];
wire [31:0] n12 = n11 & n9;
wire [31:0] n13 = old_and_input[320 +: 32];
wire [31:0] n14 = n13 & n9;
wire [31:0] n15 = old_and_input[352 +: 32];
wire [31:0] n16 = n15 & n1;
wire [31:0] n17 = 32'h00010000;
wire [31:0] n18 = n7 ^ n6;
wire [31:0] n19 = n18 & n6;
wire [31:0] n20 = n19 & n4;
wire [31:0] n21 = n20 & n6;
wire [31:0] n22 = 32'h0000000b;
wire [31:0] n23 = n4 >> n22[4:0];
wire [31:0] n24 = n23 & n1;
wire [31:0] n25 = n24 & n1;
wire [31:0] n26 = n25 & n1;
wire [31:0] n27 = n26 == n0;
wire [31:0] n28 = n27 & n1;
wire [31:0] n29 = n28 == n0;
wire [31:0] n30 = n29 & n1;
wire [31:0] n31 = 32'h0000000c;
wire [31:0] n32 = n21 >> n31[4:0];
wire [31:0] n33 = n32 & n1;
wire [31:0] n34 = n33 & n1;
wire [31:0] n35 = n34 & n1;
wire [31:0] n36 = n35 == n0;
wire [31:0] n37 = n36 & n1;
wire [31:0] n38 = n30 && n37;
wire [31:0] n39 = n38 & n1;
wire [31:0] n40 = n39 ? n14 : n0;
wire [31:0] n41 = n40 & n9;
wire [31:0] n42 = n39 ? n16 : n0;
wire [31:0] n43 = n42 & n1;
wire [31:0] n44 = n28 || n39;
wire [31:0] n45 = n44 & n1;
wire [31:0] n46 = n37 == n0;
wire [31:0] n47 = n46 & n1;
wire [31:0] n48 = n30 && n47;
wire [31:0] n49 = n48 & n1;
wire [31:0] n50 = n14 + n12;
wire [31:0] n51 = 32'h000001ff;
wire [31:0] n52 = n50 & n51;
wire [31:0] n53 = n52 & n9;
wire [31:0] n54 = n53 & n9;
wire [31:0] n55 = 32'h00000008;
wire [31:0] n56 = n52 >> n55[4:0];
wire [31:0] n57 = n56 & n1;
wire [31:0] n58 = n49 ? n54 : n41;
wire [31:0] n59 = n58 & n9;
wire [31:0] n60 = n49 ? n57 : n43;
wire [31:0] n61 = n60 & n1;
wire [31:0] n62 = n45 || n49;
wire [31:0] n63 = n62 & n1;
wire [31:0] n64 = n21 & n55;
wire [31:0] n65 = n64 & n55;
wire [31:0] n66 = n65 == n0;
wire [31:0] n67 = n66 & n1;
wire [31:0] n68 = n63 && n67;
wire [31:0] n69 = n68 & n1;
wire [31:0] n70 = n67 == n0;
wire [31:0] n71 = n70 & n1;
wire [31:0] n72 = n63 && n71;
wire [31:0] n73 = n72 & n1;
wire [31:0] n74 = n73 ? n10 : n12;
wire [31:0] n75 = n74 & n9;
wire [31:0] n76 = n69 || n73;
wire [31:0] n77 = n76 & n1;
wire [31:0] n78 = 32'h00000004;
wire [31:0] n79 = n21 & n78;
wire [31:0] n80 = n79 & n78;
wire [31:0] n81 = n80 == n0;
wire [31:0] n82 = n81 & n1;
wire [31:0] n83 = n82 == n0;
wire [31:0] n84 = n83 & n1;
wire [31:0] n85 = n77 && n84;
wire [31:0] n86 = n85 & n1;
wire [31:0] n87 = n10 << n1[4:0];
wire [31:0] n88 = 32'h000000fe;
wire [31:0] n89 = n87 & n88;
wire [31:0] n90 = n4 >> n1[4:0];
wire [31:0] n91 = n90 & n1;
wire [31:0] n92 = n91 & n1;
wire [31:0] n93 = n92 & n1;
wire [31:0] n94 = n89 | n93;
wire [31:0] n95 = n94 & n9;
wire [31:0] n96 = n95 & n9;
wire [31:0] n97 = n96 & n9;
wire [31:0] n98 = n86 ? n97 : n10;
wire [31:0] n99 = n98 & n9;
wire [31:0] n100 = 32'h00000010;
wire [31:0] n101 = n61 << n100[4:0];
wire [31:0] n102 = n101 & n17;
wire [31:0] n103 = n102 & n17;
wire [31:0] n104 = n103 & n17;
wire [31:0] n105 = n104 & n17;
wire [31:0] n106 = n86 ? n97 : n8;
wire [31:0] n107 = n73 ? n10 : n11;
wire [31:0] n108 = old_and_input[512 +: 32];
wire [31:0] n109 = old_and_input[544 +: 32];
// word-cut 0 n0
// word-cut 1 n1
// word-cut 2 n4
// word-cut 8 n7
// word-cut 10 n10
// word-cut 11 n12
// word-cut 12 n14
// word-cut 13 n16
// word-cut 19 n17
// word-cut 20 n17
// word-cut 21 n6
// word-cut 22 n19
// word-cut 23 n21
// word-cut 24 n22
// word-cut 25 n24
// word-cut 26 n26
// word-cut 27 n28
// word-cut 28 n30
// word-cut 29 n31
// word-cut 30 n33
// word-cut 31 n35
// word-cut 32 n37
// word-cut 33 n39
// word-cut 34 n41
// word-cut 35 n43
// word-cut 37 n45
// word-cut 38 n47
// word-cut 39 n49
// word-cut 40 n52
// word-cut 41 n9
// word-cut 42 n54
// word-cut 43 n55
// word-cut 44 n57
// word-cut 45 n59
// word-cut 46 n61
// word-cut 48 n63
// word-cut 49 n65
// word-cut 50 n67
// word-cut 51 n69
// word-cut 52 n71
// word-cut 53 n73
// word-cut 54 n75
// word-cut 55 n77
// word-cut 56 n78
// word-cut 57 n80
// word-cut 58 n82
// word-cut 60 n84
// word-cut 61 n86
// word-cut 62 n89
// word-cut 63 n91
// word-cut 64 n93
// word-cut 65 n95
// word-cut 66 n97
// word-cut 67 n99
// word-cut 70 n100
// word-cut 71 n102
// word-cut 72 n104
// word-cut 74 n0
// word-cut 75 n105
assign next_state[0 +: 32] = 32'b0;
assign next_state[32 +: 32] = 32'b0;
assign next_state[64 +: 32] = 32'b0;
assign next_state[96 +: 32] = 32'b0;
assign next_state[128 +: 32] = 32'b0;
assign next_state[160 +: 32] = 32'b0;
assign next_state[192 +: 32] = n4;
assign next_state[224 +: 32] = 32'b0;
assign next_state[256 +: 32] = n106;
assign next_state[288 +: 32] = n107;
assign next_state[320 +: 32] = n59;
assign next_state[352 +: 32] = n61;
assign next_state[384 +: 32] = 32'b0;
assign next_state[416 +: 32] = 32'b0;
assign next_state[448 +: 32] = 32'b0;
assign next_state[480 +: 32] = 32'b0;
assign next_state[512 +: 32] = n105;
assign next_state[544 +: 32] = n17;
assign next_state[576 +: 32] = 32'b0;
endmodule
module bio_sampled(input clk, restart, sample_enable, input [31:0] sampled_gpio, output reg [31:0] pad_data, pad_oe);
reg [607:0] state; wire [607:0] next_state;
bio_cut_step evaluate({sampled_gpio,state},next_state);
always @(posedge clk) begin
  if (restart) begin
    state[192 +: 32] <= 32'h00000000;
    state[256 +: 32] <= 32'h00000000;
    state[288 +: 32] <= 32'h00000000;
    state[320 +: 32] <= 32'h00000000;
    state[352 +: 32] <= 32'h00000000;
    state[512 +: 32] <= 32'h00000000;
    state[544 +: 32] <= 32'h00010000;
    pad_data <= 32'h00000000;
    pad_oe <= 32'h00010000;
  end else if (sample_enable) begin
    pad_data <= state[512 +: 32];
    pad_oe <= state[544 +: 32];
    state <= next_state;
  end
end
endmodule
module serial_pdm(
    input wire clk,
    input wire DATA,
    input wire LATCH,
    input wire RESET_n,
    input wire SHIFT_CLK,
    input wire TICK,
    output wire led
);
wire [31:0] bio$raw = {1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, TICK, RESET_n, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, LATCH, SHIFT_CLK, DATA, 1'b0};
reg bio$start = 1'b1;
always @(posedge clk) bio$start <= 1'b0;
(* ASYNC_REG="TRUE" *) reg [31:0] bio$meta, bio$samples;
always @(posedge clk) begin bio$meta <= bio$raw; bio$samples <= bio$meta; end
reg [8:0] bio$phase; wire bio$tick = bio$phase == 9'd499;
always @(posedge clk) if (bio$start || bio$tick) bio$phase <= 0; else bio$phase <= bio$phase + 1'b1;
wire [31:0] bio$data, bio$oe;
bio_sampled bio$core(.clk(clk), .restart(bio$start), .sample_enable(bio$tick), .sampled_gpio(bio$samples), .pad_data(bio$data), .pad_oe(bio$oe));
assign led = !bio$start & bio$data[16] & bio$oe[16];
endmodule
