// Technology mapping of Yosys single-bit primitives after arithmetic lowering.
// flatten records hierarchy provenance in this zero-port cell. It has no
// hardware implementation; consume it before emitting any physical netlist.
(* techmap_celltype = "$scopeinfo" *)
module erase_scopeinfo #(parameter TYPE = "") (); endmodule

module \$_AND_ (input A,B,output Y); AND2_X1 _TECHMAP_REPLACE_ (.A(A),.B(B),.Y(Y)); endmodule
module \$_OR_ (input A,B,output Y); OR2 _TECHMAP_REPLACE_ (.A(A),.B(B),.Y(Y)); endmodule
module \$_XOR_ (input A,B,output Y); XOR2 _TECHMAP_REPLACE_ (.A(A),.B(B),.Y(Y)); endmodule
module \$_NOT_ (input A,output Y); INV_X1 _TECHMAP_REPLACE_ (.A(A),.Y(Y)); endmodule
module \$_MUX_ (input A,B,S,output Y); MUX2 _TECHMAP_REPLACE_ (.A(A),.B(B),.S(S),.Y(Y)); endmodule
module \$_XNOR_ (input A,B,output Y); XNOR2 _TECHMAP_REPLACE_ (.A(A),.B(B),.Y(Y)); endmodule
module \$_NAND_ (input A,B,output Y); NAND2 _TECHMAP_REPLACE_ (.A(A),.B(B),.Y(Y)); endmodule
module \$_NOR_ (input A,B,output Y); NOR2 _TECHMAP_REPLACE_ (.A(A),.B(B),.Y(Y)); endmodule
