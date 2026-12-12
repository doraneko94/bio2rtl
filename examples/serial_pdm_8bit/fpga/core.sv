module sampled_loop(input reset,time_ref,input [31:0] gpio_sample,output [31:0] data,oe);
reg [8:0] phase; wire wrap=(phase==9'd511);
reg [31:0] sync1,sync2,published;
reg elapsed; always @(posedge time_ref or posedge reset) begin if(reset) elapsed<=0; else if(wrap) elapsed<=1; end
wire tick=elapsed && phase==2;
reg [31:0] stored_x6; wire [31:0] x6=stored_x6;
reg [31:0] stored_x8; wire [31:0] x8=((stored_x8 & 32'h000000ff) | 32'h00000000);
reg [31:0] stored_x9; wire [31:0] x9=((stored_x9 & 32'h000000ff) | 32'h00000000);
reg [31:0] stored_x10; wire [31:0] x10=((stored_x10 & 32'h000000ff) | 32'h00000000);
reg [31:0] stored_x11; wire [31:0] x11=((stored_x11 & 32'h00ffffff) | 32'h00000000);
reg [31:0] stored_pad_data; wire [31:0] pad_data=((stored_pad_data & 32'h00010000) | 32'h00000000);
reg [31:0] stored_pad_oe; wire [31:0] pad_oe=((stored_pad_oe & 32'h00010000) | 32'h00010000);
reg [31:0] stored_gpio_mask; wire [31:0] gpio_mask=((stored_gpio_mask & 32'h00010000) | 32'h00010000);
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
sample_38 sampled(.x1(32'b0),.x2(32'b0),.x3(32'b0),.x4(32'b0),.x5(32'b0),.x6(x6),.x7(32'b0),.x8(x8),.x9(x9),.x10(x10),.x11(x11),.x12(32'b0),.x13(32'b0),.x14(32'b0),.x15(32'b0),.pad_data(pad_data),.pad_oe(pad_oe),.gpio_mask(gpio_mask),.gpio_sample(sync2),.next_x1(sampled_next_x1),.next_x2(sampled_next_x2),.next_x3(sampled_next_x3),.next_x4(sampled_next_x4),.next_x5(sampled_next_x5),.next_x6(sampled_next_x6),.next_x7(sampled_next_x7),.next_x8(sampled_next_x8),.next_x9(sampled_next_x9),.next_x10(sampled_next_x10),.next_x11(sampled_next_x11),.next_x12(sampled_next_x12),.next_x13(sampled_next_x13),.next_x14(sampled_next_x14),.next_x15(sampled_next_x15),.next_pad_data(sampled_next_pad_data),.next_pad_oe(sampled_next_pad_oe),.next_gpio_mask(sampled_next_gpio_mask),.next_pc(sampled_next_pc),.changes(sampled_changes),.covered(sampled_covered));
reg [31:0] published_oe; always @(posedge time_ref or posedge reset) begin if(reset) published_oe<=32'h00000000; else if(tick) published_oe<=pad_oe; end
assign data=published & 32'h00010000; assign oe=reset ? 32'b0 : published_oe;
always @(posedge time_ref or posedge reset) begin if(reset) begin phase<=0; sync1<=0; sync2<=0; published<=32'h00000000;
stored_x6<=32'h00000000;
stored_x8<=32'h00000000;
stored_x9<=32'h00000000;
stored_x10<=32'h00000000;
stored_x11<=32'h00000000;
stored_pad_data<=32'h00000000;
stored_pad_oe<=32'h00010000;
stored_gpio_mask<=32'h00010000;
end else begin phase<=wrap ? 0 : phase+1'b1; sync1<=gpio_sample; sync2<=sync1; if(tick) begin published<=pad_data & 32'h00010000;
stored_x6<=sampled_next_x6;
stored_x8<=sampled_next_x8;
stored_x9<=sampled_next_x9;
stored_x10<=sampled_next_x10;
stored_x11<=sampled_next_x11;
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
wire [31:0] n24 = 32'h0000000b;
wire [31:0] n25 = n2 >> n24[4:0];
wire [31:0] n26 = n25 & n1;
wire [31:0] n27 = n26 == n0;
wire [31:0] n28 = n27 == n0;
wire [31:0] n29 = 32'h0000000c;
wire [31:0] n30 = n23 >> n29[4:0];
wire [31:0] n31 = n30 & n1;
wire [31:0] n32 = n31 == n0;
wire [31:0] n33 = n28 && n32;
wire [31:0] n34 = n33 ? n12 : n0;
wire [31:0] n35 = n33 ? n13 : n0;
wire [31:0] n36 = n33 ? n31 : n26;
wire [31:0] n37 = n27 || n33;
wire [31:0] n38 = n32 == n0;
wire [31:0] n39 = n28 && n38;
wire [31:0] n40 = n12 + n11;
wire [31:0] n41 = 32'h000000ff;
wire [31:0] n42 = n40 & n41;
wire [31:0] n43 = 32'h00000008;
wire [31:0] n44 = n40 >> n43[4:0];
wire [31:0] n45 = n39 ? n42 : n34;
wire [31:0] n46 = n39 ? n44 : n35;
wire [31:0] n47 = n39 ? n40 : n36;
wire [31:0] n48 = n37 || n39;
wire [31:0] n49 = n23 & n43;
wire [31:0] n50 = n49 == n0;
wire [31:0] n51 = n48 && n50;
wire [31:0] n52 = n50 == n0;
wire [31:0] n53 = n48 && n52;
wire [31:0] n54 = n53 ? n10 : n11;
wire [31:0] n55 = n51 || n53;
wire [31:0] n56 = 32'h00000004;
wire [31:0] n57 = n23 & n56;
wire [31:0] n58 = n57 == n0;
wire [31:0] n59 = n55 && n58;
wire [31:0] n60 = n58 == n0;
wire [31:0] n61 = n55 && n60;
wire [31:0] n62 = n10 << n1[4:0];
wire [31:0] n63 = n2 >> n1[4:0];
wire [31:0] n64 = n63 & n1;
wire [31:0] n65 = n62 | n64;
wire [31:0] n66 = n65 & n41;
wire [31:0] n67 = n61 ? n66 : n10;
wire [31:0] n68 = n61 ? n64 : n57;
wire [31:0] n69 = n59 || n61;
wire [31:0] n70 = 32'h00000010;
wire [31:0] n71 = n46 << n70[4:0];
wire [31:0] n72 = n71 & n20;
wire [31:0] n73 = n20 ^ n21;
wire [31:0] n74 = n18 & n73;
wire [31:0] n75 = n74 | n72;
wire [31:0] n76 = n18 ^ n75;
wire [31:0] n77 = n76 & n19;
wire [31:0] n78 = n19 ^ n19;
wire [31:0] n79 = n78 || n77;
wire [31:0] n80 = 32'h00000038;
assign next_x1=n3;
assign next_x2=n4;
assign next_x3=n5;
assign next_x4=n6;
assign next_x5=n2;
assign next_x6=n2;
assign next_x7=n23;
assign next_x8=n67;
assign next_x9=n54;
assign next_x10=n45;
assign next_x11=n46;
assign next_x12=n71;
assign next_x13=n15;
assign next_x14=n16;
assign next_x15=n17;
assign next_pad_data=n75;
assign next_pad_oe=n19;
assign next_gpio_mask=n20;
assign next_pc=n80;
assign changes=n79;
assign covered=n69;
endmodule
