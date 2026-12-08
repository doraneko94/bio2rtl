// One instruction in the pinned CPU with arbitrary words on its two register
// read ports. The reset prefix is explicit, and all physical write strobes
// between the first and second instruction launches are counted.
module retire(input clk,reset,input [31:0] a,b,output ok,output reg done,
    output reg good,output [31:0] pc,output [5:0] wa,output wen,launch);
    parameter WORD=32'h13;
    reg [31:0] lhs,rhs;
    always @(posedge clk) if(reset) begin lhs<=a; rhs<=b; end
    wire [31:0] expect_data,expect_delta;
    wire [5:0] expect_rd,source1,source2;
    oracle #(.WORD(WORD)) spec(lhs,rhs,expect_rd,source1,source2,expect_data,expect_delta);
    wire [5:0] ra,rb;
    wire [31:0] wd,addr;
    wire [3:0] wstrb;
    wire valid;
    reg valid_d,dead;
    wire ready=valid_d && !dead && valid;
    reg [31:0] rdata;
    // Registered local RAM read and ready logic, external address disabled.
    always @(posedge clk) begin
        valid_d<=valid;
        dead<=valid_d && ready;
        if(valid) rdata<=addr==0 ? (WORD[1:0]==3 ? WORD : {16'h0001,WORD[15:0]}) : 32'h00000013;
    end
    wire [31:0] r1=ra==source1 ? lhs : ra==source2 ? rhs : 32'h62ca57a1;
    wire [31:0] r2=rb==source1 ? lhs : rb==source2 ? rhs : 32'h62ca57a1;
    wire trap;
    picorv32 cpu(.clk(clk),.resetn(!reset),.mem_valid(valid),.mem_ready(ready),.mem_rdata(rdata),
        .mem_addr(addr),.mem_wstrb(wstrb),.pcpi_wr(1'b0),.pcpi_rd(32'd0),.pcpi_wait(1'b0),.pcpi_ready(1'b0),.irq(32'd0),
        .cpuregs_bus_rdata1(r1),.cpuregs_bus_rdata2(r2),.cpuregs_bus_raddr1(ra),.cpuregs_bus_raddr2(rb),
        .cpuregs_bus_wen(wen),.cpuregs_bus_wdata(wd),.cpuregs_bus_waddr(wa),.launch_next_insn(launch),.reg_pc(pc),.trap(trap));
    reg started,retired,seen_write;
    wire write_ok=!wen || (!seen_write && wa==expect_rd && wd==expect_data && expect_rd!=0);
    always @(posedge clk) begin
        if(reset) begin
            started<=0; retired<=0; done<=0; good<=1; seen_write<=0;
        end else if (!done) begin
            if(retired) begin done<=1; good<=good && pc==expect_delta; end
            else begin
                good<=good && !trap && (!valid || wstrb==0) && (!started || write_ok);
                if(!started && launch) started<=1;
                if(started && wen) seen_write<=1;
                if(started && launch) begin
                    retired<=1;
                    good<=good && !trap && (!valid || wstrb==0) && write_ok && ((seen_write || wen)==(expect_rd!=0));
                end
            end
        end
    end
    assign ok=done && good;
endmodule
