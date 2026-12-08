// Core, synchronous instruction RAM contents, and registered local read handshakes.
// The register file is cut at its real ports. The taken/not-taken fork is only
// active for a conditional branch in the execute stage; its real comparator is
// still an output for checking feasible outcomes.
module control(input clk,rst,take,memory_hold,input [31:0] a,b,padding,dma_data,events,input dma_grant,
`ifdef SAMPLED_QUANTUM
    input parked_dead, output quantum_stutter,
`endif
    output boundary,cmp_active,predicate,output uniform_readback,output [31:0] pc,
    output [10:0] checked_load_words,output read_inside_image,
    output wen,ren1,ren2,output [5:0] wa,ra,rb,output [31:0] wd,
    output local_read_pending,local_dead,ext_addr,output parked_quiet,halt,hold_required,resource_quiet,external_request,output trap,output valid,output [3:0] wstrb,output [31:0] addr);
    reg valid_d,dead; reg ext_q; assign ext_addr=ext_q;
    assign local_read_pending=valid_d; assign local_dead=dead;
    wire [31:0] la_addr;
    wire la_write,la_read,es,ec,stall;
    wire [3:0] fr,fw,gpio_strobes;
    picorv32_regs_bio sideband(.clk(clk),.reset_n(!rst),.wen(wen),.waddr(wa),.wdata(wd),
        .ren1(ren1),.ren2(ren2),.raddr1(ra),.raddr2(rb),.aggregated_events(events),
        .gpio_set_valid(gpio_strobes[0]),.gpio_clr_valid(gpio_strobes[1]),.gpdir_set_valid(gpio_strobes[2]),.gpdir_clr_valid(gpio_strobes[3]),
        .regfifo_rd(fr),.regfifo_wr(fw),.quanta_halt(halt),.stalling_for_event(stall),
        .event_set_valid(es),.event_clr_valid(ec));
    assign resource_quiet=({fr,fw,es,ec,stall}==0);
    assign parked_quiet=resource_quiet && !halt && gpio_strobes==0;
    wire external_la=|la_addr[31:28];
    assign external_request=external_la && (la_read || la_write || (valid && !ready));
`ifdef SAMPLED_QUANTUM
    // On a held registered read ACLK keeps updating the dead-response bit.
    // Every parity of intervening ACLK edges is admitted at the resumed edge.
    wire ready=valid && valid_d && !((wen && wa==20 && memory_hold) ? parked_dead : dead);
`else
    wire ready=valid && valid_d && !dead;
`endif
    `include "rom.vh"
`ifdef VERIFIED_LOAD_WORDS
    assign checked_load_words=`VERIFIED_LOAD_WORDS;
    // Any valid bus request selects the local registered RAM output. Check its
    // actual ten word-address bits, including speculative and discarded reads.
    assign read_inside_image=!valid || {1'b0,addr[11:2]} < checked_load_words;
`else
    assign checked_load_words=0;
    assign read_inside_image=1;
`endif
`ifdef UNIFORM_IMEM_READBACK
    // Full-bank write/readback establishes this relation in the RAM macro.
    // Every subsequent address returns that same value until a write.
    assign uniform_readback=1'b1;
    wire [31:0] memory_data=instruction(0,0);
`else
    assign uniform_readback=1'b0;
    reg [31:0] memory_data;
`endif
`ifdef SAMPLED_QUANTUM
    // The registered bank and response advance on ACLK even if the CPU clock
    // is parked on x20. Only dead may vary on any number of those ACLKs.
    assign quantum_stutter=(halt==(wen && wa==20)) && (!halt ||
        (gpio_strobes==0 && resource_quiet && ext_q==external_la &&
        valid_d==((valid && !ext_addr) || valid_d)
        && (!valid || memory_data==instruction(addr,padding))));
`endif
`ifdef SAMPLED_QUANTUM
    assign hold_required=1;
`else
    assign hold_required=valid_d && !(valid && !ext_addr);
`endif
    always @(posedge clk) begin
        ext_q<=external_la;
        valid_d<=(valid && !ext_addr) || (memory_hold && valid_d);
        dead<=valid_d && ready;
`ifndef UNIFORM_IMEM_READBACK
        if(valid) begin
`ifdef ZERO_SIM_RAM
            memory_data<=instruction(addr,32'd0);
`else
            memory_data<=instruction(addr,padding);
`endif
        end
`endif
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
    picorv32 cpu(.clk(clk),.resetn(!rst),.mem_valid(valid),.mem_ready(ext_addr ? dma_grant : ready),.mem_rdata(ext_addr ? dma_data : memory_data),
        .mem_la_addr(la_addr),.mem_la_write(la_write),.mem_la_read(la_read),
        .mem_addr(addr),.mem_wstrb(wstrb),.pcpi_wr(1'b0),.pcpi_rd(32'd0),.pcpi_wait(1'b0),.pcpi_ready(1'b0),.irq(32'd0),
        .cpuregs_bus_rdata1(a),.cpuregs_bus_rdata2(ra==rb ? a : b),.cpuregs_bus_raddr1(ra),.cpuregs_bus_raddr2(rb),
        .cpuregs_bus_wen(wen),.cpuregs_bus_wdata(wd),.cpuregs_bus_waddr(wa),
        .cpuregs_bus_ren1(ren1),.cpuregs_bus_ren2(ren2),.launch_next_insn(launch),.instr_jal(jal),.cpu_state(state),.reg_pc(pc),.trap(trap),
        .is_beq_bne_blt_bge_bltu_bgeu(is_branch),.alu_out_0(predicate),.alu_out_0_cut_i(cmp_active ? take : predicate));
endmodule
