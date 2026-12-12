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
reg [31:0] state16;
reg [31:0] state17;
reg [31:0] tmp0;
reg [31:0] tmp1;
reg [31:0] and_in0; always @* begin case (phase)
0: and_in0 = snapshot;
2,4,5,6,7: and_in0 = tmp1;
default: and_in0 = tmp0; endcase end
reg [31:0] and_in1; always @* begin case (phase)
9,10,11: and_in1 = 32'h00000007;
0,2: and_in1 = 32'h0000000f;
13,15,16: and_in1 = 32'h00070000;
default: and_in1 = 32'h000f0000; endcase end
wire [31:0] result_and = and_in0 & and_in1;
reg [31:0] shl_in0; always @* begin case (phase)
12: shl_in0 = tmp0;
default: shl_in0 = tmp1; endcase end
wire [31:0] shl_in1 = 32'h00000010;
wire [31:0] result_shl = shl_in0 << shl_in1[4:0];
wire [31:0] shr_in0 = tmp0;
wire [31:0] shr_in1 = 32'h00000001;
wire [31:0] result_shr = shr_in0 >> shr_in1[4:0];
wire [31:0] xor_in0 = tmp0;
wire [31:0] xor_in1 = 32'h00000009;
wire [31:0] result_xor = xor_in0 ^ xor_in1;
reg [31:0] write0; always @* begin case (phase)
12: write0 = result_shl;
8: write0 = result_shr;
default: write0 = result_and; endcase end
reg [0:0] enable0; always @* begin case (phase)
1,2,3,4,5,6,7: enable0 = 1'b0;
default: enable0 = 1'b1; endcase end
always @(posedge clk or posedge restart) if (restart) tmp0 <= 0; else if (active && phase < 17 && enable0) tmp0 <= write0;
reg [31:0] write1; always @* begin case (phase)
3: write1 = result_shl;
1: write1 = result_xor;
default: write1 = result_and; endcase end
reg [0:0] enable1; always @* begin case (phase)
1,2,3,4,5,6,7: enable1 = 1'b1;
default: enable1 = 1'b0; endcase end
always @(posedge clk or posedge restart) if (restart) tmp1 <= 0; else if (active && phase < 17 && enable1) tmp1 <= write1;
always @(posedge clk or posedge restart) begin if (restart) begin
phase<=0; active<=0; snapshot<=0;
state16 <= 32'h00050000;
pad_data <= 32'h00000000;
state17 <= 32'h00050000;
pad_oe <= 32'h00000000;
end else if (!active && sample_enable) begin
snapshot<=sampled_gpio; pad_data<=state16; pad_oe<=state17; phase<=0; active<=1;
end else if (active && phase==17) begin
active<=0;
state16 <= tmp1;
state17 <= tmp0;
end else if (active) phase<=phase+1'b1;
end
endmodule
