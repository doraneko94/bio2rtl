module sampled_loop(input reset,time_ref,input [31:0] gpio_sample,output [31:0] data,oe);
reg [8:0] phase; wire wrap=(phase==9'd511);
reg [31:0] sync1,sync2;
reg elapsed; always @(posedge time_ref or posedge reset) begin if(reset) elapsed<=0; else if(wrap) elapsed<=1; end
wire tick=elapsed && phase==2;
wire [31:0] d,en;
always @(posedge time_ref or posedge reset) if(reset) begin phase<=0; sync1<=0; sync2<=0; end else begin phase<=wrap ? 0 : phase+1'b1; sync1<=gpio_sample & 32'h0000000f; sync2<=sync1; end
bio_sampled core(time_ref,reset,tick,sync2,d,en); assign data=d & 32'hffffffff; assign oe=reset ? 32'b0 : en; endmodule
module bio_sampled(input clk,restart,sample_enable,input [31:0] sampled_gpio,output reg [31:0] pad_data,pad_oe);
reg active; reg [4:0] phase; reg [31:0] snapshot;
reg [31:0] state8;
reg [31:0] state9;
reg [31:0] state16;
reg [31:0] state17;
reg [31:0] tmp0;
reg [31:0] tmp1;
reg [31:0] tmp2;
reg [31:0] tmp3;
wire [31:0] add_in0 = tmp1;
wire [31:0] add_in1 = tmp3;
wire [31:0] result_add = add_in0 + add_in1;
reg [31:0] and_in0; always @* begin case (phase)
0: and_in0 = snapshot;
1: and_in0 = state8;
2: and_in0 = state9;
3,10,12,13,14: and_in0 = tmp0;
6,7,8: and_in0 = tmp1;
4: and_in0 = tmp3;
default: and_in0 = tmp2; endcase end
reg [31:0] and_in1; always @* begin case (phase)
16: and_in1 = 32'h0000000c;
0,18: and_in1 = 32'h0000000f;
20,21,22,23: and_in1 = 32'h000f0000;
default: and_in1 = 32'h00000003; endcase end
wire [31:0] result_and = and_in0 & and_in1;
wire [31:0] or_in0 = tmp2;
wire [31:0] or_in1 = tmp1;
wire [31:0] result_or = or_in0 | or_in1;
reg [31:0] shl_in0; always @* begin case (phase)
15: shl_in0 = tmp0;
default: shl_in0 = tmp2; endcase end
reg [31:0] shl_in1; always @* begin case (phase)
15: shl_in1 = 32'h00000002;
default: shl_in1 = 32'h00000010; endcase end
wire [31:0] result_shl = shl_in0 << shl_in1[4:0];
wire [31:0] shr_in0 = tmp0;
wire [31:0] shr_in1 = 32'h00000002;
wire [31:0] result_shr = shr_in0 >> shr_in1[4:0];
wire [31:0] xor_in0 = tmp2;
wire [31:0] xor_in1 = tmp0;
wire [31:0] result_xor = xor_in0 ^ xor_in1;
reg [31:0] write0; always @* begin case (phase)
9: write0 = result_shr;
11: write0 = result_xor;
default: write0 = result_and; endcase end
reg [0:0] enable0; always @* begin case (phase)
0,9,10,11,12,13,14: enable0 = 1'b1;
default: enable0 = 1'b0; endcase end
always @(posedge clk or posedge restart) if (restart) tmp0 <= 0; else if (active && phase < 24 && enable0) tmp0 <= write0;
reg [31:0] write1; always @* begin case (phase)
5: write1 = result_add;
default: write1 = result_and; endcase end
reg [0:0] enable1; always @* begin case (phase)
1,5,6,7,8: enable1 = 1'b1;
default: enable1 = 1'b0; endcase end
always @(posedge clk or posedge restart) if (restart) tmp1 <= 0; else if (active && phase < 24 && enable1) tmp1 <= write1;
reg [31:0] write2; always @* begin case (phase)
17: write2 = result_or;
15,19: write2 = result_shl;
default: write2 = result_and; endcase end
reg [0:0] enable2; always @* begin case (phase)
2,15,16,17,18,19,20,21,22,23: enable2 = 1'b1;
default: enable2 = 1'b0; endcase end
always @(posedge clk or posedge restart) if (restart) tmp2 <= 0; else if (active && phase < 24 && enable2) tmp2 <= write2;
wire [31:0] write3 = result_and;
reg [0:0] enable3; always @* begin case (phase)
3,4: enable3 = 1'b1;
default: enable3 = 1'b0; endcase end
always @(posedge clk or posedge restart) if (restart) tmp3 <= 0; else if (active && phase < 24 && enable3) tmp3 <= write3;
always @(posedge clk or posedge restart) begin if (restart) begin
phase<=0; active<=0; snapshot<=0;
state8 <= 32'h00000001;
state9 <= 32'h00000002;
state16 <= 32'h00000000;
pad_data <= 32'h00000000;
state17 <= 32'h000f0000;
pad_oe <= 32'h00000000;
end else if (!active && sample_enable) begin
snapshot<=sampled_gpio; pad_data<=state16; pad_oe<=state17; phase<=0; active<=1;
end else if (active && phase==24) begin
active<=0;
state8 <= tmp1;
state9 <= tmp0;
state16 <= tmp2;
state17 <= 32'h000f0000;
end else if (active) phase<=phase+1'b1;
end
endmodule
