// Independent event-by-event specification, including initialization and all
// observable bits of each live BIO word. Every external entry word is free.
module registered_contract(input commit,initialize,input [31:0] x1,x2,x3,x4,x5,x6,x7,x8,x9,x10,x11,x12,x13,x14,x15, output ok);
    wire [31:0] a,b,c,d,poly;
    bio_word_state dut(.commit(commit),.initialize(initialize),.x1(x1),.x2(x2),.x3(x3),.x4(x4),.x5(x5),.x6(x6),.x7(x7),.x8(x8),.x9(x9),.x10(x10),.x11(x11),.x12(x12),.x13(x13),.x14(x14),.x15(x15),.state_x3(a)
`ifdef COUNT64
        ,.state_x4(b)
`endif
`ifdef COUNT4X8
        ,.state_x4(b),.state_x5(c),.state_x6(d)
`endif
`ifdef CRC32
        ,.state_x12(poly)
`endif
    );
    wire clear = initialize || x7[6];
`ifdef COUNT64
    reg [63:0] value;
    always @(posedge commit) value <= clear ? 0 : value + x7[1];
    assign ok={b,a}==value;
`elsif COUNT4X8
    reg [7:0] v0,v1,v2,v3;
    always @(posedge commit) begin
        v0 <= clear ? 0 : v0+x7[1];
        v1 <= clear ? 0 : v1+x7[2];
        v2 <= clear ? 0 : v2+x7[3];
        v3 <= clear ? 0 : v3+x7[4];
    end
    assign ok = (a=={24'd0,v0} && b=={24'd0,v1} && c=={24'd0,v2} && d=={24'd0,v3});
`else
    reg [31:0] value;
`ifdef CRC32
    wire feedback=value[31]^x7[5];
    wire [31:0] update={value[30:0],1'b0} ^ (feedback ? 32'h04c11db7 : 32'd0);
    assign ok=a==value && poly==32'h04c11db7;
`else
`ifdef SHIFT32
    wire [31:0] update={value[30:0],x7[5]};
`else
    wire [31:0] update=value+1;
`endif
    assign ok=a==value;
`endif
    always @(posedge commit) value <= clear ? 0 : (x7[1] ? update : value);
`endif
endmodule
