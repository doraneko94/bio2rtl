module top(input wire reset, input wire clk, input wire pin0, input wire pin1, input wire pin2, input wire pin3, input wire pin4, input wire pin5, input wire pin6, input wire pin7, output wire pin8);
wire [31:0] d, oe;
assign pin8 = oe[8] ? d[8] : 1'bz;
wire [31:0] raw = {1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, pin7, pin6, pin5, pin4, pin3, pin2, pin1, pin0};
(* ASYNC_REG="TRUE" *) reg [31:0] meta, samples;
(* ASYNC_REG="TRUE" *) reg [1:0] reset_pipe;
always @(posedge clk or posedge reset) if(reset) reset_pipe <= 2'b11; else reset_pipe <= {reset_pipe[0],1'b0};
always @(posedge clk) begin meta <= raw; samples <= meta; end
reg [13:0] phase; wire tick = phase == 14'd16383;
always @(posedge clk) if (reset_pipe[1] || tick) phase <= 0; else phase <= phase + 1'b1;
bio_sampled core(clk,reset_pipe[1],tick,samples,d,oe);
endmodule
