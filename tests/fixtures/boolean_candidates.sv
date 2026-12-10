module candidate_fixture (
  input logic [2:0] x,
  input wire [2:0] y
);
wire [2:0] fold = x + y;
wire d_P00_store = fold[0];
wire d_P01_store = ~(x[1] & y[0]);
wire d_P03_store = x[2] ^ (y[0] ? x[1] : y[1]);
wire [1:0] d_P08 = {fold[1] ^ y[0], fold[2] >> x[0]};
wire alias = d_P00_store;
wire [1:0] missing;
assign missing[0] = x[0];
endmodule
