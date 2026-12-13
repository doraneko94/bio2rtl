module sampled_loop(input reset,time_ref,input [31:0] gpio_sample,output [31:0] data,oe);
reg [8:0] phase; wire wrap=(phase==9'd511);
reg [31:0] sync1,sync2,published;
reg elapsed; always @(posedge time_ref or posedge reset) begin if(reset) elapsed<=0; else if(wrap) elapsed<=1; end
wire tick=elapsed && phase==2;
reg [31:0] stored_x1; wire [31:0] x1=((stored_x1 & 32'h00000034) | 32'h00000000);
reg [31:0] stored_x13; wire [31:0] x13=((stored_x13 & 32'h00010000) | 32'h00010000);
reg [31:0] stored_pad_data; wire [31:0] pad_data=((stored_pad_data & 32'h00000000) | 32'h00000000);
reg [31:0] stored_pad_oe; wire [31:0] pad_oe=((stored_pad_oe & 32'h00010000) | 32'h00000000);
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
sample_10 sampled(.x1(x1),.x2(32'b0),.x3(32'b0),.x4(32'b0),.x5(32'b0),.x6(32'b0),.x7(32'b0),.x8(32'b0),.x9(32'b0),.x10(32'b0),.x11(32'b0),.x12(32'b0),.x13(x13),.x14(32'b0),.x15(32'b0),.pad_data(pad_data),.pad_oe(pad_oe),.gpio_mask(gpio_mask),.gpio_sample(sync2),.next_x1(sampled_next_x1),.next_x2(sampled_next_x2),.next_x3(sampled_next_x3),.next_x4(sampled_next_x4),.next_x5(sampled_next_x5),.next_x6(sampled_next_x6),.next_x7(sampled_next_x7),.next_x8(sampled_next_x8),.next_x9(sampled_next_x9),.next_x10(sampled_next_x10),.next_x11(sampled_next_x11),.next_x12(sampled_next_x12),.next_x13(sampled_next_x13),.next_x14(sampled_next_x14),.next_x15(sampled_next_x15),.next_pad_data(sampled_next_pad_data),.next_pad_oe(sampled_next_pad_oe),.next_gpio_mask(sampled_next_gpio_mask),.next_pc(sampled_next_pc),.changes(sampled_changes),.covered(sampled_covered));
reg [31:0] published_oe; always @(posedge time_ref or posedge reset) begin if(reset) published_oe<=32'h00000000; else if(tick) published_oe<=pad_oe; end
assign data=published & 32'h00010000; assign oe=reset ? 32'b0 : published_oe;
always @(posedge time_ref or posedge reset) begin if(reset) begin phase<=0; sync1<=0; sync2<=0; published<=32'h00000000;
stored_x1<=32'h00000010;
stored_x13<=32'h00010000;
stored_pad_data<=32'h00000000;
stored_pad_oe<=32'h00000000;
stored_gpio_mask<=32'h00010000;
end else begin phase<=wrap ? 0 : phase+1'b1; sync1<=gpio_sample; sync2<=sync1; if(tick) begin published<=pad_data & 32'h00010000;
stored_x1<=sampled_next_x1;
stored_x13<=sampled_next_x13;
stored_pad_data<=sampled_next_pad_data;
stored_pad_oe<=sampled_next_pad_oe;
stored_gpio_mask<=sampled_next_gpio_mask;
end end end
endmodule
module sample_10(input [31:0] x1,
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
wire [31:0] n21 = n2 & n1;
wire [31:0] n22 = n21 == n0;
wire [31:0] n23 = n22 == n0;
wire [31:0] n24 = 32'hffffffff;
wire [31:0] n25 = n15 & n20;
wire [31:0] n26 = n19 | n25;
wire [31:0] n27 = n18 ^ n18;
wire [31:0] n28 = n27 & n19;
wire [31:0] n29 = n19 ^ n26;
wire [31:0] n30 = n29 || n28;
wire [31:0] n31 = 32'h00000010;
wire [31:0] n32 = 32'h00000024;
wire [31:0] n33 = n23 ? n32 : n31;
wire [31:0] n34 = n23 ? n26 : n19;
wire [31:0] n35 = n23 ? n30 : n0;
wire [31:0] n36 = n22 || n23;
wire [31:0] n37 = n3 == n31;
wire [31:0] n38 = n37 && n23;
wire [31:0] n39 = 32'h00000002;
wire [31:0] n40 = n2 & n39;
wire [31:0] n41 = n40 == n0;
wire [31:0] n42 = n41 == n0;
wire [31:0] n43 = n25 ^ n24;
wire [31:0] n44 = n19 & n43;
wire [31:0] n45 = n19 ^ n44;
wire [31:0] n46 = n45 || n28;
wire [31:0] n47 = n41 ? n32 : n31;
wire [31:0] n48 = n41 ? n19 : n44;
wire [31:0] n49 = n41 ? n0 : n46;
wire [31:0] n50 = n42 || n41;
wire [31:0] n51 = n3 == n32;
wire [31:0] n52 = n51 && n42;
wire [31:0] n53 = n51 ? n47 : n33;
wire [31:0] n54 = n51 ? n7 : n21;
wire [31:0] n55 = n51 ? n40 : n8;
wire [31:0] n56 = n51 ? n48 : n34;
wire [31:0] n57 = n51 ? n49 : n35;
wire [31:0] n58 = n51 ? n50 : n36;
assign next_x1=n53;
assign next_x2=n4;
assign next_x3=n5;
assign next_x4=n6;
assign next_x5=n54;
assign next_x6=n55;
assign next_x7=n9;
assign next_x8=n10;
assign next_x9=n11;
assign next_x10=n12;
assign next_x11=n13;
assign next_x12=n14;
assign next_x13=n15;
assign next_x14=n16;
assign next_x15=n17;
assign next_pad_data=n18;
assign next_pad_oe=n56;
assign next_gpio_mask=n20;
assign next_pc=n53;
assign changes=n57;
assign covered=n58;
endmodule
