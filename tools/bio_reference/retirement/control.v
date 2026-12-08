// Core, synchronous instruction RAM contents, and registered local read handshakes.
// The register file is cut at its real ports. The taken/not-taken fork is only
// active for a conditional branch in the execute stage; its real comparator is
// still an output for checking feasible outcomes.
module control(input clk,rst,take,input [31:0] a,b,padding,
    output boundary,cmp_active,predicate,output [31:0] pc,
    output wen,ren1,ren2,output [5:0] wa,ra,rb,output [31:0] wd,
    output trap,output valid,output [3:0] wstrb,output [31:0] addr);
    reg valid_d,dead;
    wire ready=valid && valid_d && !dead;
    reg [31:0] memory_data;
    `include "rom.vh"
    always @(posedge clk) begin
        valid_d<=valid;
        dead<=valid_d && ready;
        if(valid) memory_data<=instruction(addr,padding);
    end
    wire [7:0] state;
    wire is_branch;
    // Direct JAL completes in fetch and has no operand-read stage. Observe
    // reg_pc just after its launch, the same age as the ordinary read boundary.
    wire launch,jal;
    reg jumped;
    always @(posedge clk) jumped<=!rst && launch && jal;
    assign boundary=state==8'h20 || jumped;
    assign cmp_active=state==8'h08 && is_branch;
    picorv32 cpu(.clk(clk),.resetn(!rst),.mem_valid(valid),.mem_ready(ready),.mem_rdata(memory_data),
        .mem_addr(addr),.mem_wstrb(wstrb),.pcpi_wr(1'b0),.pcpi_rd(32'd0),.pcpi_wait(1'b0),.pcpi_ready(1'b0),.irq(32'd0),
        .cpuregs_bus_rdata1(a),.cpuregs_bus_rdata2(ra==rb ? a : b),.cpuregs_bus_raddr1(ra),.cpuregs_bus_raddr2(rb),
        .cpuregs_bus_wen(wen),.cpuregs_bus_wdata(wd),.cpuregs_bus_waddr(wa),
        .cpuregs_bus_ren1(ren1),.cpuregs_bus_ren2(ren2),.launch_next_insn(launch),.instr_jal(jal),.cpu_state(state),.reg_pc(pc),.trap(trap),
        .is_beq_bne_blt_bge_bltu_bgeu(is_branch),.alu_out_0(predicate),.alu_out_0_cut_i(cmp_active ? take : predicate));
endmodule
