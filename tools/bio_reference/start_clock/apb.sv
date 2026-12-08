// Control-register cone for A=0, SFRCNT=1, DW=12 and FRMASK=0.
// Both CDCs and the normal simulation clock cell are instantiated unchanged.
`include "template.sv"
// Normal apb_cr with one word, FRMASK=0, no reversal and the default IV=0.
module clock_config #(parameter A=0, DW=32)
    (input pclk,resetn,psel,penable,pwrite,sfrlock,
     input [11:0] paddr,input [31:0] pwdata,output [DW-1:0] cr);
    localparam AW=12,IV=0,i=0;
    wire [AW-1:0] sfrpaddr=A;
    logic [DW-1:0] sfrdatarr[1];
    wire apbwr,sfrsel[1];
    `include "register_write.svh"
    assign cr=sfrdatarr[0];
endmodule

module apb_start #(parameter RESTART_DIVIDER = 1'b1, parameter BANK = 0)
                (input [5:0] host, input [8:0] other_command, input quantum_read,cpu_event,external_pin,
                 input [3:0] reads,writes,readable,writable,
                 output saw_reset,output run_after_reset,output reg owner_at_or_before_reset,
                 output no_run_command, output restart_cleared,output internal_undivided,output core_parked,
                 output reg owner_at_or_before_advance,output reg repeated_reset,output reg ran_before_reset);
    wire aclk,pclk,resetn,psel,penable,watch;
    assign {aclk,pclk,resetn,psel,penable,watch}=host;
    wire [11:0] paddr=0,sfrpaddr=0;
    // Peer enable and restart fields stay independent for both command forms.
    wire [31:0] pwdata={20'b0,other_command[8:6],RESTART_DIVIDER[0],other_command[5:3],1'b1,other_command[2:0],1'b1};
    wire pwrite=1,sfrlock=0,reset=~resetn;
    localparam AW=12,IV=12'b0,i=0;
    logic [11:0] sfrdatarr[1];
    wire [11:0] regular_bits=sfrdatarr[0];
    logic [7:0] self_clear_bits;
    logic ar;
    wire apbwr,sfrapbwr,sfrsel[1];
    wire ctl_action=ar,ctl_action_sync,ctl_action_sync_ack,self_clear=ctl_action_sync_ack;
    wire [11:0] cr;
    wire [3:0] clkdiv_restart,restart,en;
    assign {clkdiv_restart,restart,en}=cr;
    `include "ctrl_write.svh"
    `include "crossing.svh"
    wire [4:0] extclk_gpio_0,extclk_gpio_1,extclk_gpio_2,extclk_gpio_3;
    wire [3:0] use_extclk;
    wire [15:0] div_int[4];
    wire [7:0] div_frac[4],unused_div[4];
    `include "clock_config.svh"
    assign internal_undivided=!use_extclk[BANK] && !div_int[BANK] && !div_frac[BANK];
    wire reset_at_core,run,open,core_clk;
    clock_start bank(.aclk(aclk),.reset_n(resetn),.ctl_action_sync(ctl_action_sync),
        .en(en[BANK]),.restart(restart[BANK]),.clkdiv_restart(clkdiv_restart[BANK]),
        .use_extclk(use_extclk[BANK]),.divider(div_int[BANK]),.fraction(div_frac[BANK]),.selected(external_pin),
        .quanta_halt(quantum_read),.cpu_reads(reads),.cpu_writes(writes),
        .regfifo_readable(readable),.regfifo_writable(writable),.cpu_event(cpu_event),
        .core_runs(run),.core_reset(reset_at_core),.gate_open(open));
    wire stall=!open,cmatpg=0;
    `include "gate_instance.svh"
    assign core_parked=!run && !core_clk && !open;
    reg seen;
    always @(posedge core_clk or negedge watch)
        if (!watch) seen<=0;
        else if (reset_at_core) seen<=1;
    // Both synchronous consumers see pre-edge values. Include the first
    // reset-qualified edge: RAM may sample the still-frozen master on that edge.
    always @(posedge aclk or negedge watch)
        if (!watch) owner_at_or_before_reset<=0;
        else if (run && !seen) owner_at_or_before_reset<=1;
    reg advanced;
    always @(posedge core_clk or negedge watch)
        if (!watch) advanced<=0;
        else advanced<=1;
    always @(posedge aclk or negedge watch)
        if (!watch) owner_at_or_before_advance<=0;
        else if (run && !advanced) owner_at_or_before_advance<=1;
    // The registered RAM shares ACLK. Two consecutive reset-qualified core
    // edges include an ACLK after the CPU has dropped its valid output.
    reg reset_history;
    always @(posedge core_clk or negedge watch) begin
        if (!watch) begin
            reset_history<=0;
            repeated_reset<=0;
            ran_before_reset<=0;
        end else begin
            reset_history<=reset_at_core;
            if (!reset_at_core && !seen) ran_before_reset<=1;
            if (reset_at_core && reset_history) repeated_reset<=1;
        end
    end
    assign no_run_command=!ar && !ctl_action_sync;
    assign restart_cleared=!(restart[BANK] || clkdiv_restart[BANK]);
    assign saw_reset=seen;
    assign run_after_reset=run && !reset_at_core;
endmodule
