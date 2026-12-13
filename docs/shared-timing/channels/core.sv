module sampled_loop(input reset,time_ref,input [31:0] gpio_sample,output [31:0] data,oe);
reg [13:0] phase; wire wrap=(phase==14'd16383);
reg [31:0] sync1,sync2;
reg elapsed; always @(posedge time_ref or posedge reset) begin if(reset) elapsed<=0; else if(wrap) elapsed<=1; end
wire tick=elapsed && phase==2;
wire [31:0] d,en;
always @(posedge time_ref or posedge reset) if(reset) begin phase<=0; sync1<=0; sync2<=0; end else begin phase<=wrap ? 0 : phase+1'b1; sync1<=gpio_sample & 32'h000000ff; sync2<=sync1; end
bio_sampled core(time_ref,reset,tick,sync2,d,en); assign data=d & 32'hffffffff; assign oe=reset ? 32'b0 : en; endmodule
module bio_sampled(input clk,restart,sample_enable,input [31:0] sampled_gpio,output reg [31:0] pad_data,pad_oe);
reg active; reg [9:0] phase; reg [31:0] snapshot;
reg [31:0] state8;
reg [31:0] state9;
reg [31:0] state16;
reg [31:0] state17;
reg [31:0] tmp0;
reg [31:0] tmp1;
reg [31:0] tmp2;
reg [31:0] add_in0; always @* begin case (phase)
3: add_in0 = state8;
default: add_in0 = tmp1; endcase end
reg [31:0] add_in1; always @* begin case (phase)
8,16,24,32,40,48,56,64,72,80,88,96,104,112,120,128,136,144,152,160,168,176,184,192,200,208,216,224,232,240,248,256,264,272,280,288,296,304,312,320,328,336,344,352,360,368,376,384,392,400,408,416,424,432,440,448,456,464,472,480,488,496,504: add_in1 = 32'h00000003;
3: add_in1 = tmp0;
default: add_in1 = tmp2; endcase end
wire [31:0] result_add = add_in0 + add_in1;
reg [31:0] and_in0; always @* begin case (phase)
0: and_in0 = snapshot;
1,2: and_in0 = tmp0;
default: and_in0 = tmp2; endcase end
reg [31:0] and_in1; always @* begin case (phase)
0,1,2: and_in1 = 32'h000000ff;
510,512: and_in1 = 32'h0000ffff;
6,14,22,30,38,46,54,62,70,78,86,94,102,110,118,126,134,142,150,158,166,174,182,190,198,206,214,222,230,238,246,254,262,270,278,286,294,302,310,318,326,334,342,350,358,366,374,382,390,398,406,414,422,430,438,446,454,462,470,478,486,494,502: and_in1 = 32'h01ffffff;
514,515,516,517: and_in1 = 32'hffff0000;
default: and_in1 = 32'hfffffff8; endcase end
wire [31:0] result_and = and_in0 & and_in1;
reg [31:0] shl_in0; always @* begin case (phase)
513: shl_in0 = tmp2;
default: shl_in0 = tmp0; endcase end
reg [31:0] shl_in1; always @* begin case (phase)
513: shl_in1 = 32'h00000010;
default: shl_in1 = 32'h00000003; endcase end
wire [31:0] result_shl = shl_in0 << shl_in1[4:0];
reg [31:0] shr_in0; always @* begin case (phase)
509: shr_in0 = tmp0;
default: shr_in0 = tmp1; endcase end
reg [31:0] shr_in1; always @* begin case (phase)
509: shr_in1 = 32'h00000008;
default: shr_in1 = 32'h00000007; endcase end
wire [31:0] result_shr = shr_in0 >> shr_in1[4:0];
reg [31:0] xor_in0; always @* begin case (phase)
4: xor_in0 = state9;
511: xor_in0 = tmp1;
default: xor_in0 = tmp0; endcase end
reg [31:0] xor_in1; always @* begin case (phase)
12,20,28,36,44,52,60,68,76,84,92,100,108,116,124,132,140,148,156,164,172,180,188,196,204,212,220,228,236,244,252,260,268,276,284,292,300,308,316,324,332,340,348,356,364,372,380,388,396,404,412,420,428,436,444,452,460,468,476,484,492,500,508: xor_in1 = 32'h0000000b;
4: xor_in1 = tmp0;
default: xor_in1 = tmp2; endcase end
wire [31:0] result_xor = xor_in0 ^ xor_in1;
reg [31:0] write0; always @* begin case (phase)
0,1,2: write0 = result_and;
default: write0 = result_xor; endcase end
reg [0:0] enable0; always @* begin case (phase)
0,1,2,4,11,12,19,20,27,28,35,36,43,44,51,52,59,60,67,68,75,76,83,84,91,92,99,100,107,108,115,116,123,124,131,132,139,140,147,148,155,156,163,164,171,172,179,180,187,188,195,196,203,204,211,212,219,220,227,228,235,236,243,244,251,252,259,260,267,268,275,276,283,284,291,292,299,300,307,308,315,316,323,324,331,332,339,340,347,348,355,356,363,364,371,372,379,380,387,388,395,396,403,404,411,412,419,420,427,428,435,436,443,444,451,452,459,460,467,468,475,476,483,484,491,492,499,500,507,508: enable0 = 1'b1;
default: enable0 = 1'b0; endcase end
always @(posedge clk or posedge restart) if (restart) tmp0 <= 0; else if (active && phase < 518 && enable0) tmp0 <= write0;
wire [31:0] write1 = result_add;
reg [0:0] enable1; always @* begin case (phase)
3,7,8,15,16,23,24,31,32,39,40,47,48,55,56,63,64,71,72,79,80,87,88,95,96,103,104,111,112,119,120,127,128,135,136,143,144,151,152,159,160,167,168,175,176,183,184,191,192,199,200,207,208,215,216,223,224,231,232,239,240,247,248,255,256,263,264,271,272,279,280,287,288,295,296,303,304,311,312,319,320,327,328,335,336,343,344,351,352,359,360,367,368,375,376,383,384,391,392,399,400,407,408,415,416,423,424,431,432,439,440,447,448,455,456,463,464,471,472,479,480,487,488,495,496,503,504: enable1 = 1'b1;
default: enable1 = 1'b0; endcase end
always @(posedge clk or posedge restart) if (restart) tmp1 <= 0; else if (active && phase < 518 && enable1) tmp1 <= write1;
reg [31:0] write2; always @* begin case (phase)
9,17,25,33,41,49,57,65,73,81,89,97,105,113,121,129,137,145,153,161,169,177,185,193,201,209,217,225,233,241,249,257,265,273,281,289,297,305,313,321,329,337,345,353,361,369,377,385,393,401,409,417,425,433,441,449,457,465,473,481,489,497,505,513: write2 = result_shl;
5,13,21,29,37,45,53,61,69,77,85,93,101,109,117,125,133,141,149,157,165,173,181,189,197,205,213,221,229,237,245,253,261,269,277,285,293,301,309,317,325,333,341,349,357,365,373,381,389,397,405,413,421,429,437,445,453,461,469,477,485,493,501,509: write2 = result_shr;
511: write2 = result_xor;
default: write2 = result_and; endcase end
reg [0:0] enable2; always @* begin case (phase)
0,1,2,3,4,7,8,11,12,15,16,19,20,23,24,27,28,31,32,35,36,39,40,43,44,47,48,51,52,55,56,59,60,63,64,67,68,71,72,75,76,79,80,83,84,87,88,91,92,95,96,99,100,103,104,107,108,111,112,115,116,119,120,123,124,127,128,131,132,135,136,139,140,143,144,147,148,151,152,155,156,159,160,163,164,167,168,171,172,175,176,179,180,183,184,187,188,191,192,195,196,199,200,203,204,207,208,211,212,215,216,219,220,223,224,227,228,231,232,235,236,239,240,243,244,247,248,251,252,255,256,259,260,263,264,267,268,271,272,275,276,279,280,283,284,287,288,291,292,295,296,299,300,303,304,307,308,311,312,315,316,319,320,323,324,327,328,331,332,335,336,339,340,343,344,347,348,351,352,355,356,359,360,363,364,367,368,371,372,375,376,379,380,383,384,387,388,391,392,395,396,399,400,403,404,407,408,411,412,415,416,419,420,423,424,427,428,431,432,435,436,439,440,443,444,447,448,451,452,455,456,459,460,463,464,467,468,471,472,475,476,479,480,483,484,487,488,491,492,495,496,499,500,503,504,507,508: enable2 = 1'b0;
default: enable2 = 1'b1; endcase end
always @(posedge clk or posedge restart) if (restart) tmp2 <= 0; else if (active && phase < 518 && enable2) tmp2 <= write2;
always @(posedge clk or posedge restart) begin if (restart) begin
phase<=0; active<=0; snapshot<=0;
state8 <= 32'h00000000;
state9 <= 32'h00000000;
state16 <= 32'h00000000;
pad_data <= 32'h00000000;
state17 <= 32'hffff0000;
pad_oe <= 32'h00000000;
end else if (!active && sample_enable) begin
snapshot<=sampled_gpio; pad_data<=state16; pad_oe<=state17; phase<=0; active<=1;
end else if (active && phase==518) begin
active<=0;
state8 <= tmp1;
state9 <= tmp0;
state16 <= tmp2;
state17 <= 32'hffff0000;
end else if (active) phase<=phase+1'b1;
end
endmodule
