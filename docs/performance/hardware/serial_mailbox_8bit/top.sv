module top(input wire reset, input wire clk, input wire pin1, input wire pin2, input wire pin3, input wire pin11, input wire pin12, output wire pin16);
wire [31:0] d, oe;
assign pin16 = oe[16] ? d[16] : 1'bz;
wire [31:0] raw = {1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, pin12, pin11, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, 1'b0, pin3, pin2, pin1, 1'b0};
(* ASYNC_REG="TRUE" *) reg [1:0] reset_pipe;
always @(posedge clk or posedge reset) if(reset) reset_pipe<=3; else reset_pipe<={reset_pipe[0],1'b0};
sampled_loop core(.reset(reset_pipe[1]),.time_ref(clk),.gpio_sample(raw),.data(d),.oe(oe));
endmodule
