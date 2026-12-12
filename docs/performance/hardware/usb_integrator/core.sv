module sampled_loop(input reset,time_ref,input [31:0] gpio_sample,output [31:0] data,oe);
reg [8:0] phase; wire wrap=(phase==9'd511);
reg [31:0] sync1,sync2,published;
reg elapsed; always @(posedge time_ref or posedge reset) begin if(reset) elapsed<=0; else if(wrap) elapsed<=1; end
wire tick=elapsed && phase==2;
reg [31:0] stored_x6; wire [31:0] x6=stored_x6;
reg [31:0] stored_x8; wire [31:0] x8=stored_x8;
reg [31:0] stored_pad_data; wire [31:0] pad_data=((stored_pad_data & 32'h12007038) | 32'h00000000);
reg [31:0] stored_pad_oe; wire [31:0] pad_oe=((stored_pad_oe & 32'h12007038) | 32'h12007038);
reg [31:0] stored_gpio_mask; wire [31:0] gpio_mask=((stored_gpio_mask & 32'h12007038) | 32'h12007038);
wire [31:0] sampled_next_x1;
wire [31:0] sampled_next_x2;
wire [31:0] sampled_next_x3;
wire [31:0] sampled_next_x4;
wire [31:0] sampled_next_x5;
wire [31:0] sampled_next_x6;
wire [31:0] sampled_next_x7;
wire [31:0] sampled_next_x8;
wire [31:0] sampled_next_x9;
wire [31:0] sampled_next_x10;
wire [31:0] sampled_next_x11;
wire [31:0] sampled_next_x12;
wire [31:0] sampled_next_x13;
wire [31:0] sampled_next_x14;
wire [31:0] sampled_next_x15;
wire [31:0] sampled_next_pad_data;
wire [31:0] sampled_next_pad_oe;
wire [31:0] sampled_next_gpio_mask;
wire [31:0] sampled_next_pc;
wire [31:0] sampled_changes;
wire [31:0] sampled_covered;
sample_38 sampled(.x1(32'b0),.x2(32'b0),.x3(32'b0),.x4(32'b0),.x5(32'b0),.x6(x6),.x7(32'b0),.x8(x8),.x9(32'b0),.x10(32'b0),.x11(32'b0),.x12(32'b0),.x13(32'b0),.x14(32'b0),.x15(32'b0),.pad_data(pad_data),.pad_oe(pad_oe),.gpio_mask(gpio_mask),.gpio_sample(sync2),.next_x1(sampled_next_x1),.next_x2(sampled_next_x2),.next_x3(sampled_next_x3),.next_x4(sampled_next_x4),.next_x5(sampled_next_x5),.next_x6(sampled_next_x6),.next_x7(sampled_next_x7),.next_x8(sampled_next_x8),.next_x9(sampled_next_x9),.next_x10(sampled_next_x10),.next_x11(sampled_next_x11),.next_x12(sampled_next_x12),.next_x13(sampled_next_x13),.next_x14(sampled_next_x14),.next_x15(sampled_next_x15),.next_pad_data(sampled_next_pad_data),.next_pad_oe(sampled_next_pad_oe),.next_gpio_mask(sampled_next_gpio_mask),.next_pc(sampled_next_pc),.changes(sampled_changes),.covered(sampled_covered));
reg [31:0] published_oe; always @(posedge time_ref or posedge reset) begin if(reset) published_oe<=32'h00000000; else if(tick) published_oe<=pad_oe; end
assign data=published & 32'h12007038; assign oe=reset ? 32'b0 : published_oe;
always @(posedge time_ref or posedge reset) begin if(reset) begin phase<=0; sync1<=0; sync2<=0; published<=32'h00000000;
stored_x6<=32'h00000000;
stored_x8<=32'h00000000;
stored_pad_data<=32'h00000000;
stored_pad_oe<=32'h12007038;
stored_gpio_mask<=32'h12007038;
end else begin phase<=wrap ? 0 : phase+1'b1; sync1<=gpio_sample; sync2<=sync1; if(tick) begin published<=pad_data & 32'h12007038;
stored_x6<=sampled_next_x6;
stored_x8<=sampled_next_x8;
stored_pad_data<=sampled_next_pad_data;
stored_pad_oe<=sampled_next_pad_oe;
stored_gpio_mask<=sampled_next_gpio_mask;
end end end
endmodule
module sample_38(input [31:0] x1,
input [31:0] x2,
input [31:0] x3,
input [31:0] x4,
input [31:0] x5,
input [31:0] x6,
input [31:0] x7,
input [31:0] x8,
input [31:0] x9,
input [31:0] x10,
input [31:0] x11,
input [31:0] x12,
input [31:0] x13,
input [31:0] x14,
input [31:0] x15,
input [31:0] pad_data,
input [31:0] pad_oe,
input [31:0] gpio_mask,
input [31:0] gpio_sample,
output [31:0] next_x1,
output [31:0] next_x2,
output [31:0] next_x3,
output [31:0] next_x4,
output [31:0] next_x5,
output [31:0] next_x6,
output [31:0] next_x7,
output [31:0] next_x8,
output [31:0] next_x9,
output [31:0] next_x10,
output [31:0] next_x11,
output [31:0] next_x12,
output [31:0] next_x13,
output [31:0] next_x14,
output [31:0] next_x15,
output [31:0] next_pad_data,
output [31:0] next_pad_oe,
output [31:0] next_gpio_mask,
output [31:0] next_pc, changes, covered);
wire [31:0] n0 = 32'h00000000;
wire [31:0] n1 = 32'h00000001;
wire [31:0] n2 = gpio_sample;
wire [31:0] n3 = x1;
wire [31:0] n4 = x2;
wire [31:0] n5 = x3;
wire [31:0] n6 = x4;
wire [31:0] n7 = x5;
wire [31:0] n8 = x6;
wire [31:0] n9 = x7;
wire [31:0] n10 = x8;
wire [31:0] n11 = x9;
wire [31:0] n12 = x10;
wire [31:0] n13 = x11;
wire [31:0] n14 = x12;
wire [31:0] n15 = x13;
wire [31:0] n16 = x14;
wire [31:0] n17 = x15;
wire [31:0] n18 = pad_data;
wire [31:0] n19 = pad_oe;
wire [31:0] n20 = gpio_mask;
wire [31:0] n21 = 32'hffffffff;
wire [31:0] n22 = n8 ^ n21;
wire [31:0] n23 = n22 & n2;
wire [31:0] n24 = 32'h00000004;
wire [31:0] n25 = n2 & n24;
wire [31:0] n26 = n25 == n0;
wire [31:0] n27 = n26 == n0;
wire [31:0] n28 = 32'h00000002;
wire [31:0] n29 = n23 & n28;
wire [31:0] n30 = n29 == n0;
wire [31:0] n31 = n27 && n30;
wire [31:0] n32 = n31 ? n10 : n0;
wire [31:0] n33 = n31 ? n11 : n0;
wire [31:0] n34 = n31 ? n29 : n25;
wire [31:0] n35 = n26 || n31;
wire [31:0] n36 = n30 == n0;
wire [31:0] n37 = n27 && n36;
wire [31:0] n38 = 32'h00000010;
wire [31:0] n39 = n2 >> n38[4:0];
wire [31:0] n40 = 32'h0000000f;
wire [31:0] n41 = n39 & n40;
wire [31:0] n42 = 32'h00000013;
wire [31:0] n43 = n2 >> n42[4:0];
wire [31:0] n44 = 32'h00000030;
wire [31:0] n45 = n43 & n44;
wire [31:0] n46 = n41 | n45;
wire [31:0] n47 = n43 >> n1[4:0];
wire [31:0] n48 = 32'h000000c0;
wire [31:0] n49 = n47 & n48;
wire [31:0] n50 = n46 | n49;
wire [31:0] n51 = n10 + n50;
wire [31:0] n52 = 32'h000000ff;
wire [31:0] n53 = n52 < n51;
wire [31:0] n54 = n37 && n53;
wire [31:0] n55 = n54 ? n52 : n32;
wire [31:0] n56 = n54 ? n11 : n33;
wire [31:0] n57 = n54 ? n50 : n34;
wire [31:0] n58 = n54 ? n51 : n14;
wire [31:0] n59 = n35 || n54;
wire [31:0] n60 = n53 == n0;
wire [31:0] n61 = n37 && n60;
wire [31:0] n62 = n61 ? n51 : n55;
wire [31:0] n63 = n61 ? n11 : n56;
wire [31:0] n64 = n61 ? n50 : n57;
wire [31:0] n65 = n61 ? n51 : n58;
wire [31:0] n66 = n59 || n61;
wire [31:0] n67 = 32'h00000007;
wire [31:0] n68 = n62 & n67;
wire [31:0] n69 = 32'h00000003;
wire [31:0] n70 = n68 << n69[4:0];
wire [31:0] n71 = 32'h00000008;
wire [31:0] n72 = n62 & n71;
wire [31:0] n73 = 32'h00000009;
wire [31:0] n74 = n72 << n73[4:0];
wire [31:0] n75 = n70 | n74;
wire [31:0] n76 = n62 >> n24[4:0];
wire [31:0] n77 = n76 & n1;
wire [31:0] n78 = 32'h00000019;
wire [31:0] n79 = n77 << n78[4:0];
wire [31:0] n80 = n75 | n79;
wire [31:0] n81 = 32'h00000005;
wire [31:0] n82 = n62 >> n81[4:0];
wire [31:0] n83 = n82 & n1;
wire [31:0] n84 = 32'h0000001c;
wire [31:0] n85 = n83 << n84[4:0];
wire [31:0] n86 = n80 | n85;
wire [31:0] n87 = 32'h00000006;
wire [31:0] n88 = n62 >> n87[4:0];
wire [31:0] n89 = n88 & n1;
wire [31:0] n90 = 32'h0000000d;
wire [31:0] n91 = n89 << n90[4:0];
wire [31:0] n92 = n86 | n91;
wire [31:0] n93 = n62 >> n67[4:0];
wire [31:0] n94 = n93 & n1;
wire [31:0] n95 = 32'h0000000e;
wire [31:0] n96 = n94 << n95[4:0];
wire [31:0] n97 = n92 | n96;
wire [31:0] n98 = n97 & n20;
wire [31:0] n99 = n20 ^ n21;
wire [31:0] n100 = n18 & n99;
wire [31:0] n101 = n100 | n98;
wire [31:0] n102 = n18 ^ n101;
wire [31:0] n103 = n102 & n19;
wire [31:0] n104 = n19 ^ n19;
wire [31:0] n105 = n104 || n103;
wire [31:0] n106 = 32'h00000038;
assign next_x1=n3;
assign next_x2=n4;
assign next_x3=n5;
assign next_x4=n6;
assign next_x5=n2;
assign next_x6=n2;
assign next_x7=n23;
assign next_x8=n62;
assign next_x9=n63;
assign next_x10=n12;
assign next_x11=n97;
assign next_x12=n96;
assign next_x13=n15;
assign next_x14=n16;
assign next_x15=n17;
assign next_pad_data=n101;
assign next_pad_oe=n19;
assign next_gpio_mask=n20;
assign next_pc=n106;
assign changes=n105;
assign covered=n66;
endmodule
