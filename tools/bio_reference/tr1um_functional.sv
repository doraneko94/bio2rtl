// Functional digital cells for replaying generated structural Verilog.
// DEL4 needs a nonzero delay for edge detectors. 1 ns is a test-model delay,
// not a characterized TR-1um propagation time. Stimulus dwell is >= 1 us.
`timescale 1ns/1ps
module AND2_X1(input A,B, output Y); assign Y = A & B; endmodule
module AND3_X1(input A,B,C, output Y); assign Y = A & B & C; endmodule
module AND4_X1(input A,B,C,D, output Y); assign Y = A & B & C & D; endmodule
module OR2(input A,B, output Y); assign Y = A | B; endmodule
module OR3(input A,B,C, output Y); assign Y = A | B | C; endmodule
module OR4(input A,B,C,D, output Y); assign Y = A | B | C | D; endmodule
module NAND2(input A,B, output Y); assign Y = ~(A & B); endmodule
module NAND3(input A,B,C, output Y); assign Y = ~(A & B & C); endmodule
module NAND4(input A,B,C,D, output Y); assign Y = ~(A & B & C & D); endmodule
module NOR2(input A,B, output Y); assign Y = ~(A | B); endmodule
module NOR3(input A,B,C, output Y); assign Y = ~(A | B | C); endmodule
module XOR2(input A,B, output Y); assign Y = A ^ B; endmodule
module XNOR2(input A,B, output Y); assign Y = ~(A ^ B); endmodule
module MUX2(input A,B,S, output Y); assign Y = S ? B : A; endmodule
module INV_X1(input A, output Y); assign Y = ~A; endmodule
module INV_X4(input A, output Y); assign Y = ~A; endmodule
module CLKBUF_X4(input A, output Y); assign Y = A; endmodule
module DEL4(input A, output Y); assign #1 Y = A; endmodule
module DFFR(input CK,D,RST, output reg Q, output QB);
    always @(posedge CK or posedge RST) if (RST) Q <= 0; else Q <= D;
    assign QB = ~Q;
endmodule
