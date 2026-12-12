module top(input wire reset, input wire clk, input wire pin0, input wire pin1, input wire pin2, input wire pin3, input wire pin4, input wire pin5, input wire pin6, input wire pin7, output wire pin16, output wire pin17, output wire pin18, output wire pin19, output wire pin20, output wire pin21, output wire pin22, output wire pin23, output wire pin24, output wire pin25, output wire pin26, output wire pin27, output wire pin28, output wire pin29, output wire pin30, output wire pin31);
wire [31:0] d, oe;
assign pin16 = oe[16] ? d[16] : 1'bz;
assign pin17 = oe[17] ? d[17] : 1'bz;
assign pin18 = oe[18] ? d[18] : 1'bz;
assign pin19 = oe[19] ? d[19] : 1'bz;
assign pin20 = oe[20] ? d[20] : 1'bz;
assign pin21 = oe[21] ? d[21] : 1'bz;
assign pin22 = oe[22] ? d[22] : 1'bz;
assign pin23 = oe[23] ? d[23] : 1'bz;
assign pin24 = oe[24] ? d[24] : 1'bz;
assign pin25 = oe[25] ? d[25] : 1'bz;
assign pin26 = oe[26] ? d[26] : 1'bz;
assign pin27 = oe[27] ? d[27] : 1'bz;
assign pin28 = oe[28] ? d[28] : 1'bz;
assign pin29 = oe[29] ? d[29] : 1'bz;
assign pin30 = oe[30] ? d[30] : 1'bz;
assign pin31 = oe[31] ? d[31] : 1'bz;
wire [31:0] raw = {1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, pin7, pin6, pin5, pin4, pin3, pin2, pin1, pin0};
(* ASYNC_REG="TRUE" *) reg [31:0] meta, samples;
(* ASYNC_REG="TRUE" *) reg [1:0] reset_pipe;
always @(posedge clk or posedge reset) if(reset) reset_pipe <= 2'b11; else reset_pipe <= {reset_pipe[0],1'b0};
always @(posedge clk) begin meta <= raw; samples <= meta; end
reg [13:0] phase; wire tick = phase == 14'd16383;
always @(posedge clk) if (reset_pipe[1] || tick) phase <= 0; else phase <= phase + 1'b1;
bio_sampled core(clk,reset_pipe[1],tick,samples,d,oe);
endmodule
