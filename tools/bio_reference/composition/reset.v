// Check entry to the instruction invariant in the actual sequential network.
// The independent frozen ROM has an arbitrary initial read output. One reset
// edge precedes the monitored interval. No cuts on comparator or Quantum.
module reset_entry(input clk, rst, input [31:0] a,b,padding,dma_data,events,
                   input dma_grant, output idle, drained, prefix_ok, joined, image_response);
    wire branch,halt,boundary,wen,quiet,external_request,trap,valid,inside_ram,pending,dead;
    wire [5:0] wa;
    wire [31:0] pc,wd;
    wire [31:0] ram_word;
    assign image_response=`IMAGE_MEMBER;
    wire [3:0] wstrb;
    wire [`ENTRY_WIDTH-1:0] observed;
    control dut(.clk(clk),.rst(rst),.take(branch),.predicate(branch),
        `ifdef SAMPLED
        .parked_dead(dead),
`endif
        .memory_hold(halt),.halt(halt),.a(a),.b(b),.padding(padding),
        .dma_data(dma_data),.events(events),.dma_grant(dma_grant),.wen(wen),
        .wa(wa),.wd(wd),.pc(pc),.boundary(boundary),.resource_quiet(quiet),
        .external_request(external_request),.trap(trap),.valid(valid),.wstrb(wstrb),
        .read_inside_image(inside_ram),.local_read_pending(pending),.local_dead(dead),
        .entry_bits(observed),.last_ram_word(ram_word));

    reg running, bad, stack_written, outside_cube;
    always @(posedge clk) begin
        if (rst) begin
            running<=1;
            bad<=0;
            stack_written<=0;
            outside_cube<=0;
        end else if (running) begin
            if (boundary) begin
                running<=0;
                bad<=bad || pc!=0 || !stack_written;
                outside_cube<=observed!=`ENTRY_VALUE;
            end else begin
                bad<=bad || !quiet || external_request || trap || !inside_ram ||
                     (valid && |wstrb) || (wen && (wa!=2 || wd!=4095 || stack_written));
                stack_written<=stack_written || wen;
            end
        end
    end
    assign idle=!pending && !dead;
    assign drained=!pending;
    assign prefix_ok=!running && !bad;
    assign joined=prefix_ok && !outside_cube;
endmodule
