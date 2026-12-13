module sampled_loop(input reset,time_ref,input [31:0] gpio_sample,output [31:0] data,oe);
reg [13:0] phase; wire wrap=(phase==14'd16383);
reg [31:0] sync1,sync2;
reg elapsed; always @(posedge time_ref or posedge reset) begin if(reset) elapsed<=0; else if(wrap) elapsed<=1; end
wire tick=elapsed && phase==2;
wire [31:0] d,en;
always @(posedge time_ref or posedge reset) if(reset) begin phase<=0; sync1<=0; sync2<=0; end else begin phase<=wrap ? 0 : phase+1'b1; sync1<=gpio_sample & 32'h000000ff; sync2<=sync1; end
bio_sampled core(time_ref,reset,tick,sync2,d,en); assign data=d & 32'hffffffff; assign oe=reset ? 32'b0 : en; endmodule
module bio_sampled(input clk,restart,sample_enable,input [31:0] sampled_gpio,output reg [31:0] pad_data,pad_oe);
reg active; reg [8:0] phase; reg [31:0] snapshot;
reg [31:0] state8;
reg [31:0] state16;
reg [31:0] state17;
reg [31:0] tmp0;
reg [31:0] tmp1;
reg [31:0] add_in0; always @* begin case (phase)
3: add_in0 = state8;
default: add_in0 = tmp0; endcase end
reg [31:0] add_in1; always @* begin case (phase)
10,21,32,43,54,65,76,87,98,109,120,131,142,153,164,175,186,197,208,219,230,241,252,263,274,285,296: add_in1 = 32'hfffffffd;
3: add_in1 = tmp0;
default: add_in1 = tmp1; endcase end
wire [31:0] result_add = add_in0 + add_in1;
reg [31:0] and_in0; always @* begin case (phase)
0: and_in0 = snapshot;
1,2: and_in0 = tmp0;
default: and_in0 = tmp1; endcase end
reg [31:0] and_in1; always @* begin case (phase)
0,1,2: and_in1 = 32'h000000ff;
12,23,34,45,56,67,78,89,100,111,122,133,144,155,166,177,188,199,210,221,232,243,254,265,276,287,298: and_in1 = 32'h001fffff;
5,16,27,38,49,60,71,82,93,104,115,126,137,148,159,170,181,192,203,214,225,236,247,258,269,280,291: and_in1 = 32'h07ffffff;
302,303,304,305: and_in1 = 32'hffff0000;
default: and_in1 = 32'hfffffff0; endcase end
wire [31:0] result_and = and_in0 & and_in1;
wire [31:0] shl_in0 = tmp0;
reg [31:0] shl_in1; always @* begin case (phase)
301: shl_in1 = 32'h00000010;
default: shl_in1 = 32'h00000004; endcase end
wire [31:0] result_shl = shl_in0 << shl_in1[4:0];
wire [31:0] shr_in0 = tmp0;
reg [31:0] shr_in1; always @* begin case (phase)
4,15,26,37,48,59,70,81,92,103,114,125,136,147,158,169,180,191,202,213,224,235,246,257,268,279,290: shr_in1 = 32'h00000005;
default: shr_in1 = 32'h0000000b; endcase end
wire [31:0] result_shr = shr_in0 >> shr_in1[4:0];
wire [31:0] xor_in0 = tmp0;
reg [31:0] xor_in1; always @* begin case (phase)
13,24,35,46,57,68,79,90,101,112,123,134,145,156,167,178,189,200,211,222,233,244,255,266,277,288,299: xor_in1 = 32'h00000047;
default: xor_in1 = tmp1; endcase end
wire [31:0] result_xor = xor_in0 ^ xor_in1;
reg [31:0] write0; always @* begin case (phase)
0,1,2: write0 = result_and;
6,13,17,24,28,35,39,46,50,57,61,68,72,79,83,90,94,101,105,112,116,123,127,134,138,145,149,156,160,167,171,178,182,189,193,200,204,211,215,222,226,233,237,244,248,255,259,266,270,277,281,288,292,299: write0 = result_xor;
default: write0 = result_add; endcase end
reg [0:0] enable0; always @* begin case (phase)
0,1,2,3,6,9,10,13,14,17,20,21,24,25,28,31,32,35,36,39,42,43,46,47,50,53,54,57,58,61,64,65,68,69,72,75,76,79,80,83,86,87,90,91,94,97,98,101,102,105,108,109,112,113,116,119,120,123,124,127,130,131,134,135,138,141,142,145,146,149,152,153,156,157,160,163,164,167,168,171,174,175,178,179,182,185,186,189,190,193,196,197,200,201,204,207,208,211,212,215,218,219,222,223,226,229,230,233,234,237,240,241,244,245,248,251,252,255,256,259,262,263,266,267,270,273,274,277,278,281,284,285,288,289,292,295,296,299,300: enable0 = 1'b1;
default: enable0 = 1'b0; endcase end
always @(posedge clk or posedge restart) if (restart) tmp0 <= 0; else if (active && phase < 306 && enable0) tmp0 <= write0;
reg [31:0] write1; always @* begin case (phase)
7,18,29,40,51,62,73,84,95,106,117,128,139,150,161,172,183,194,205,216,227,238,249,260,271,282,293,301: write1 = result_shl;
4,11,15,22,26,33,37,44,48,55,59,66,70,77,81,88,92,99,103,110,114,121,125,132,136,143,147,154,158,165,169,176,180,187,191,198,202,209,213,220,224,231,235,242,246,253,257,264,268,275,279,286,290,297: write1 = result_shr;
default: write1 = result_and; endcase end
reg [0:0] enable1; always @* begin case (phase)
0,1,2,3,6,9,10,13,14,17,20,21,24,25,28,31,32,35,36,39,42,43,46,47,50,53,54,57,58,61,64,65,68,69,72,75,76,79,80,83,86,87,90,91,94,97,98,101,102,105,108,109,112,113,116,119,120,123,124,127,130,131,134,135,138,141,142,145,146,149,152,153,156,157,160,163,164,167,168,171,174,175,178,179,182,185,186,189,190,193,196,197,200,201,204,207,208,211,212,215,218,219,222,223,226,229,230,233,234,237,240,241,244,245,248,251,252,255,256,259,262,263,266,267,270,273,274,277,278,281,284,285,288,289,292,295,296,299,300: enable1 = 1'b0;
default: enable1 = 1'b1; endcase end
always @(posedge clk or posedge restart) if (restart) tmp1 <= 0; else if (active && phase < 306 && enable1) tmp1 <= write1;
always @(posedge clk or posedge restart) begin if (restart) begin
phase<=0; active<=0; snapshot<=0;
state8 <= 32'h00000000;
state16 <= 32'h00000000;
pad_data <= 32'h00000000;
state17 <= 32'hffff0000;
pad_oe <= 32'h00000000;
end else if (!active && sample_enable) begin
snapshot<=sampled_gpio; pad_data<=state16; pad_oe<=state17; phase<=0; active<=1;
end else if (active && phase==306) begin
active<=0;
state8 <= tmp0;
state16 <= tmp1;
state17 <= 32'hffff0000;
end else if (active) phase<=phase+1'b1;
end
endmodule
