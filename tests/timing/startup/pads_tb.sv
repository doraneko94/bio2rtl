// Replay the observed external pins on the emitted RTL at each ACLK edge.
module pads_tb;
    reg clk = 0, reset;
    reg [31:0] raw, physical_data, physical_oe;
    wire [31:0] data, oe;
    sampled_loop dut(.time_ref(clk), .reset(reset), .gpio_sample(raw), .data(data), .oe(oe));
    integer fd, restart, origin, edge_count, got;
    reg [4095:0] path;
    initial begin
        if (!$value$plusargs("edges=%s",path) || !$value$plusargs("restart=%d",restart)
            || !$value$plusargs("origin=%d",origin)) $fatal;
        fd=$fopen(path,"r");
        if (!fd || restart < origin) $fatal;
        reset=0; #1; reset=1; #1;
        edge_count=origin;
        while (!$feof(fd)) begin
            got=$fscanf(fd,"%h %h %h\n",raw,physical_data,physical_oe);
            if (got!=3) $fatal;
            edge_count=edge_count+1;
            reset=edge_count<=restart;
            #1; clk=1; #1;
            if (oe!==physical_oe || data!==physical_data)
                $fatal(1,"ACLK %0d generated DATA/OE %h/%h official %h/%h",
                       edge_count,data,oe,physical_data,physical_oe);
            clk=0; #1;
        end
        $display("Compared DATA and OE on %0d rising edges",edge_count-origin);
    end
endmodule
