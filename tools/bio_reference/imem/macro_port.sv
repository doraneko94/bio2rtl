// Work at the effective RAM clock, after the normal clock gate. The macro
// read data and every BIST driver remain independent primary inputs.
module macro_port(input clk_gate,cen_gate,wr_n,input [3:0] wr_mask_n,
                  input [9:0] addr,input [31:0] d,prior_q,
                  input ramclk,ramcen,ramgwen,input [9:0] ramaddr,
                  input [31:0] ramwen,ramwdata,input [15:0] ramtrm,output ok);
    localparam AW=10,DW=32,WORD_SIZE=8;
    wire cmatpg=0,cmbist=0;
    wire [31:0] q;
    `include "physical_port.svh"
    wire [31:0] expanded={{8{wr_mask_n[3]}},{8{wr_mask_n[2]}},{8{wr_mask_n[1]}},{8{wr_mask_n[0]}}};
    wire match_pins;
    bioram_pins ram(
        `include "macro_pins.svh"
        .read_value(prior_q),.expected({clk_gate,cen_gate,wr_n,addr,d,expanded}),.match_pins(match_pins));
    assign ok=match_pins && q==prior_q;
endmodule

module bioram_pins(input clk,cen,gwen,input [9:0] a,input [31:0] d,wen,read_value,
                   input [76:0] expected,output [31:0] q,output match_pins);
    assign q=read_value;
    assign match_pins={clk,cen,gwen,a,d,wen}==expected;
endmodule
