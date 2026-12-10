// Normal full-word writes. The extra input disconnects bit zero for the negative test.
module bank(input clk, cen, gwen, dropped_bit,
            input [9:0] a, input [31:0] d, output [31:0] q);
    bioram1kx32 ram(.clk(clk), .cen(cen), .gwen(gwen), .wen({31'b0,dropped_bit}),
                    .a(a), .d(d), .q(q));
endmodule
