// SFR/clock-domain boundary for one bank. Only normal (non-test) operation.
module clock_start(input aclk,reset_n,ctl_action_sync,en,restart,clkdiv_restart,
    input use_extclk,input [15:0] divider,input [7:0] fraction,input selected,
    input quanta_halt,input [3:0] cpu_reads,cpu_writes,regfifo_readable,regfifo_writable,
    input cpu_event,output core_runs,core_reset,gate_open);
    wire cmatpg=0, reset=~reset_n;
    logic en_sync,a_restart;
    logic a_restart_q[2];
    logic quantum,extclk_selected_q,use_extclk_aclk;
    wire extclk_selected=selected;
    wire [15:0] div_int=divider;
    wire [7:0] div_frac=fraction;
    wire penable;
    wire core_reset_n;
    // Discharged against the CPU and the official special register file in cpu.ys.
    wire [3:0] mach_regfifo_rd=core_reset_n ? cpu_reads : 0;
    wire [3:0] mach_regfifo_wr=core_reset_n ? cpu_writes : 0;
    wire stalling_for_event=core_reset_n && cpu_event;
    logic stall;
    always_ff @(posedge aclk) begin
        `include "restart.svh"
    end
    always_comb begin
        `include "stall.svh"
    end
    `include "synchronizers.svh"
    `include "divider.svh"
    reset_port cpu(
        `include "reset_pin.svh"
        .value(core_reset_n));
    assign core_reset=!core_reset_n;
    assign core_runs=en_sync;
    assign gate_open=!stall;
endmodule
module reset_port(input resetn,output value);
    assign value=resetn;
endmodule
