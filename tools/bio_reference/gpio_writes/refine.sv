// Register-file bus boundary. All unselected core data and external resources are free.
module refinement(input aclk,reset_n,wen,ren1,ren2,input [5:0] addr,ra,rb,
    input [31:0] value,pins,events,f0,f1,f2,f3,input [29:0] count,input [1:0] core,
    input [383:0] inactive_wires,output state_equal,read_ok,quiet,gpr_read_ok,gpr_write_ok);
    localparam NUM_MACH=4;
    wire [31:0] gpio_set[4],gpio_clr[4],gpdir_set[4],gpdir_clr[4];
    wire [3:0] gpio_set_valid,gpio_clr_valid,gpdir_set_valid,gpdir_clr_valid;
    assign {gpio_set_valid[3:1],gpio_clr_valid[3:1],gpdir_set_valid[3:1],gpdir_clr_valid[3:1]}=12'b0;
    genvar k; generate for (k=1;k<4;k=k+1) begin
        assign {gpio_set[k],gpio_clr[k],gpdir_set[k],gpdir_clr[k]}=inactive_wires[128*(k-1)+:128];
    end
    endgenerate
    wire [31:0] mask,ra_data,rb_data;
    wire [3:0] fr,fw;
    wire halt,stall,es,ec;
    wire [479:0] gpr;
    wire [14:0] checked_reads,checked_writes;
    genvar i; generate for (i=1;i<=15;i=i+1) begin: gpr_check
        wire [31:0] word_value=gpr[(i-1)*32+:32];
        reg [31:0] expected;
        always @(posedge aclk)
            expected<=(wen && addr==i) ? value : word_value;
        assign checked_writes[i-1]=word_value==expected;
        assign checked_reads[i-1]=(ra!=i || ra_data==word_value) && (rb!=i || rb_data==word_value);
    end endgenerate
    assign gpr_read_ok=&checked_reads;
    assign gpr_write_ok=&checked_writes;
    picorv32_regs_bio regs(.gpr_observed(gpr),.mask_observed(mask),.clk(aclk),.reset_n(reset_n),
        .wen(wen),.waddr(addr),.wdata(value),.ren1(ren1),.ren2(ren2),.raddr1(ra),.raddr2(rb),
        .gpio_pins(pins),.gpio_set(gpio_set[0]),.gpio_clr(gpio_clr[0]),
        .gpdir_set(gpdir_set[0]),.gpdir_clr(gpdir_clr[0]),.gpio_set_valid(gpio_set_valid[0]),
        .gpio_clr_valid(gpio_clr_valid[0]),.gpdir_set_valid(gpdir_set_valid[0]),.gpdir_clr_valid(gpdir_clr_valid[0]),
        .aggregated_events(events),.clk_count(count),.core_id(core),.rdata1(ra_data),.rdata2(rb_data),
        .regfifo_rdata_0(f0),.regfifo_rdata_1(f1),.regfifo_rdata_2(f2),.regfifo_rdata_3(f3),
        .regfifo_rd(fr),.regfifo_wr(fw),.event_set_valid(es),.event_clr_valid(ec),
        .quanta_halt(halt),.stalling_for_event(stall));
    wire [31:0] gpio_out_aclk,gpio_dir_aclk;
    reg [31:0] gpio_out,gpio_dir;
    wire snap_output_to_quantum=0;
    wire [1:0] snap_output_to_which=0;
    wire [3:0] penable=0;
    `include "aggregation.sv"
    reg [31:0] d,o,m,published_d,published_o;
    wire [31:0] next_d,next_o,next_m;
    gpio_write_rules compiler(d,o,m,value,addr,wen,next_d,next_o,next_m);
    always @(posedge aclk or negedge reset_n)
        if (!reset_n) begin d<=0; o<=0; m<=32'hffffffff; end
        else begin d<=next_d; o<=next_o; m<=next_m; end
    always @(posedge aclk) begin published_d<=d; published_o<=o; end
    assign state_equal=({d,o,m,published_d,published_o}=={gpio_out_aclk,gpio_dir_aclk,mask,gpio_out,gpio_dir});
    assign read_ok=(ra!=21 || ra_data==pins) && (rb!=21 || rb_data==pins)
        && (ra!=26 || ra_data==mask) && (rb!=26 || rb_data==mask);
    wire safe_reads=(ra<16 || ra==21 || ra==26) && (rb<16 || rb==21 || rb==26);
    wire safe_write=!wen || addr<16 || (addr>=21 && addr<=26);
    assign quiet=!(safe_reads && safe_write) || {fr,fw,es,ec,halt,stall}==0;
endmodule
