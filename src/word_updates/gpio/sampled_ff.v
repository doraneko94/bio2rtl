// Bit flops with positive clock and asynchronous active-high reset.
// When reset initializes a logical bit high, use the complemented output rail.
module \$_DFF_PP0_ (input C,D,R,output Q); DFFR _TECHMAP_REPLACE_(.CK(C),.D(D),.RST(R),.Q(Q)); endmodule
module \$_DFF_PP1_ (input C,D,R,output Q); wire n; INV_X1 inv(.A(D),.Y(n)); DFFR ff(.CK(C),.D(n),.RST(R),.QB(Q)); endmodule
module \$_DFFE_PP0P_ (input C,D,E,R,output Q); wire d; MUX2 sel(.A(Q),.B(D),.S(E),.Y(d)); DFFR ff(.CK(C),.D(d),.RST(R),.Q(Q)); endmodule
module \$_DFFE_PP1P_ (input C,D,E,R,output Q); wire d,n; MUX2 sel(.A(Q),.B(D),.S(E),.Y(d)); INV_X1 inv(.A(d),.Y(n)); DFFR ff(.CK(C),.D(n),.RST(R),.QB(Q)); endmodule
// Active-low enable: select feedback on E=1, new data on E=0.
module \$_DFFE_PP0N_ (input C,D,E,R,output Q); wire d; MUX2 sel(.A(D),.B(Q),.S(E),.Y(d)); DFFR ff(.CK(C),.D(d),.RST(R),.Q(Q)); endmodule
module \$_DFFE_PP1N_ (input C,D,E,R,output Q); wire d,n; MUX2 sel(.A(D),.B(Q),.S(E),.Y(d)); INV_X1 inv(.A(d),.Y(n)); DFFR ff(.CK(C),.D(n),.RST(R),.QB(Q)); endmodule
