module top(input wire reset, input wire clk, input wire pin16, input wire pin17, input wire pin18, input wire pin19, input wire pin23, input wire pin24, input wire pin26, input wire pin27, input wire pin1, input wire pin2, output wire pin3);
wire [31:0] d, oe;
assign pin3 = oe[3] ? d[3] : 1'bz;
wire [31:0] raw = {1'b0, 1'b0, 1'b0, 1'b0, pin27, pin26, 1'b0, pin24, pin23, 1'b0, 1'b0, 1'b0, pin19, pin18, pin17, pin16, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, pin2, pin1, 1'b0};
(* ASYNC_REG="TRUE" *) reg [1:0] reset_pipe;
always @(posedge clk or posedge reset) if(reset) reset_pipe<=3; else reset_pipe<={reset_pipe[0],1'b0};
sampled_loop core(.reset(reset_pipe[1]),.time_ref(clk),.gpio_sample(raw),.data(d),.oe(oe));
endmodule
