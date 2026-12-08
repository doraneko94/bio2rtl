// The external specification is the pad vector captured on earlier ACLK edges.
// This observation is before a CPU operand latch; core stalls do not clock the pad stages.
module gpio_read(input aclk, input [31:0] pins,in_invert,sync_bypass,
    input [31:0] gpio_in_snapped, input snap_input_to_quantum,
    input [5:0] ra,rb,wa, input [31:0] value,events,cycle_count,
    input [127:0] fifo, input wen,ren1,ren2,resetn, output a_ok,b_ok);
    wire [31:0] gpio_in,gpio_in_cleaned;
    reg [31:0] gpio_in_sync0,gpio_in_sync1,gpio_in_maybe_snapped;
    genvar gp; generate for(gp=0;gp<32;gp=gp+1) begin
        `include "input_pad.svh"
    end endgenerate
    `include "sync.svh"
    `include "snap.svh"
    wire [31:0] a,b;
    cpu_read_ports cpu(
        `include "core_connection.svh"
        .clk(aclk),.ra(ra),.rb(rb),.wa(wa),.value(value),.events(events),.cycle_count(cycle_count),
        .fifo(fifo),.wen(wen),.ren1(ren1),.ren2(ren2),.resetn(resetn),.a(a),.b(b));
    reg [31:0] last_pad,older_pad;
    always @(posedge aclk) begin
        last_pad<=pins^in_invert;
        older_pad<=last_pad;
    end
    wire [31:0] expected=(last_pad & sync_bypass) | (older_pad & ~sync_bypass);
    assign a_ok=(a==expected);
    assign b_ok=(b==expected);
endmodule

module cpu_read_ports(input clk, input [31:0] gpio_pins, input [5:0] ra,rb,wa,
    input [31:0] value,events,cycle_count, input [127:0] fifo,
    input wen,ren1,ren2,resetn, output [31:0] a,b);
    picorv32_regs_bio regs(
        `include "reg_connection.svh"
        .clk(clk),.raddr1(ra),.raddr2(rb),.rdata1(a),.rdata2(b),.waddr(wa),.wdata(value),
        .reset_n(resetn),.wen(wen),.ren1(ren1),.ren2(ren2),.aggregated_events(events),
        .core_id(cycle_count[31:30]),.clk_count(cycle_count[29:0]),
        .regfifo_rdata_0(fifo[31:0]),.regfifo_rdata_1(fifo[63:32]),
        .regfifo_rdata_2(fifo[95:64]),.regfifo_rdata_3(fifo[127:96]));
endmodule
