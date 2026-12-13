module pin_probe(input clk,reset,scl,sda_released,output [31:0] gpio_dir,gpio_out);
wire sda, p0, p1;
// Inputs P0/P1 are driven by the peer only while the target releases them.
assign sda = !sda_released ? 1'b0 : (gpio_dir[17] ? 1'bz : 1'b1);
assign p0 = gpio_dir[18] ? 1'bz : 1'b1;
assign p1 = gpio_dir[19] ? 1'bz : 1'b0;
top board(reset,clk,scl,sda,p0,p1);
assign gpio_dir=board.oe;
assign gpio_out=board.d;
endmodule
