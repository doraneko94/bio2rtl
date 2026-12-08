// Independent mathematical update/readout contract for the five executables.
// This module is only a test oracle. The compiler does not read it.
module wide_contract(input [31:0] x1,x2,x3,x4,x5,x6,x7,x8,x9,x10,x11,x12,x13,x14,x15, output ok, mutant_ok);
    wire [31:0] n2,n3,n4,n5,n6,n12,w3,w4,w6;
`ifdef FAULT
`ifdef COUNT64
    assign n3=w3, n6=w6;
    assign n4=(x3==32'hffffffff && x7[1] && !x7[6]) ? x4 : w4;
`elsif COUNT4X8
    assign n3=w3, n4=w4, n6=w6 & 32'hffffff7f;
`else
    assign n3=w3 & 32'h7fffffff, n4=w4, n6=w6;
`endif
`else
    assign n3=w3, n4=w4, n6=w6;
`endif
    bio_word_updates dut(.x1(x1),.x2(x2),.x3(x3),.x4(x4),.x5(x5),.x6(x6),.x7(x7),.x8(x8),.x9(x9),.x10(x10),.x11(x11),.x12(x12),.x13(x13),.x14(x14),.x15(x15)
`ifdef READOUT
        ,.next_x2(n2)
`else
        ,.next_x3(w3)
`ifdef COUNT64
        ,.next_x4(w4)
`endif
`ifdef COUNT4X8
        ,.next_x4(w4),.next_x5(n5),.next_x6(w6)
`endif
`ifdef CRC32
        ,.next_x12(n12)
`endif
`endif
    );
    // Every unused scratch entry value is arbitrary, including those entering
    // instructions that overwrite scratch registers.
    wire enable=x7[1], clear=x7[6], din=x7[5];
    wire [2:0] sel=x7[9:7];
    wire [63:0] value =
`ifdef COUNT64
        {x4,x3};
`elsif COUNT4X8
        {32'd0,x6[7:0],x5[7:0],x4[7:0],x3[7:0]};
`else
        {32'd0,x3};
`endif
    wire byte_registers=(x3|x4|x5|x6)<256;
`ifdef READOUT
    wire [63:0] shifted=value >> {sel,3'b000};
`ifdef COUNT4X8
    assign ok = !byte_registers || n2=={24'd0,shifted[7:0]};
`else
    assign ok = n2=={24'd0,shifted[7:0]};
`endif
    assign mutant_ok = n2=={24'd0,shifted[7:0]^8'h80};
`endif
`ifdef INIT
    assign ok = n3==0
`ifdef COUNT64
        && n4==0
`endif
`ifdef COUNT4X8
        && n4==0 && n5==0 && n6==0
`endif
`ifdef CRC32
        && n12==32'h04c11db7
`endif
        ;
    assign mutant_ok = n3==32'h80000000;
`endif
`ifdef STEP
`ifdef COUNT64
    wire [63:0] expected=clear ? 64'd0 : value + {63'd0,enable};
    assign ok = {n4,n3}==expected;
    // Fault: dropping the carry across the 32-bit word boundary.
    assign mutant_ok = n4==(clear ? 32'd0 : x4);
`endif
`ifdef COUNT4X8
    wire [7:0] a=x3[7:0]+x7[1], b=x4[7:0]+x7[2], c=x5[7:0]+x7[3], d=x6[7:0]+x7[4];
    assign ok = clear ? {n6,n5,n4,n3}==0 : !byte_registers ||
        {n6,n5,n4,n3}=={24'd0,d,24'd0,c,24'd0,b,24'd0,a};
    assign mutant_ok = clear || !byte_registers || n6=={24'd0,x6[7:0]};
`endif
`ifdef SHIFT32
    wire [31:0] expected=clear ? 0 : enable ? {x3[30:0],din} : x3;
    assign ok = n3==expected;
    assign mutant_ok = n3=={1'b0,expected[30:0]};
`endif
`ifdef CRC32
    wire feedback=x3[31]^din;
    wire [31:0] shifted={x3[30:0],1'b0};
    wire [31:0] expected=clear ? 0 : enable ? shifted^(feedback ? 32'h04c11db7 : 0) : x3;
    assign ok = n12==x12 && (x12!=32'h04c11db7 || n3==expected);
    assign mutant_ok = x12!=32'h04c11db7 || n3==(clear ? 0 : enable ? shifted : x3);
`endif
`ifdef COUNT32
    wire [31:0] expected=clear ? 0 : x3+{31'd0,enable};
    assign ok = n3==expected;
    // Fault: saturating at the largest value rather than wrapping.
    assign mutant_ok = clear || !enable || x3!=32'hffffffff || n3==32'hffffffff;
`endif
`endif
endmodule
