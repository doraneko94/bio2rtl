// Resolved open-drain bus at the actual board wrapper, with its two input stages.
`timescale 1ns/1ps
module testbench;
    reg clk=0,reset=0,scl=1,release_sda=1;
`ifndef BOARD_CLOCK_HALF_NS
`define BOARD_CLOCK_HALF_NS 20
`endif
    always #(`BOARD_CLOCK_HALF_NS) clk=~clk;
    tri1 sda;
    tri gpio0,gpio1;
    reg external_enable=0;
    assign sda=release_sda ? 1'bz:1'b0;
    assign gpio0=external_enable ? 1'b1:1'bz;
    assign gpio1=external_enable ? 1'b0:1'bz;
    top dut(.reset(reset),.clk(clk),.pin16(scl),.pin17(sda),.pin18(gpio0),.pin19(gpio1));
    bit rated_profile=0;
    integer before_rise=480, high_time=480, after_fall=480;
    task hold; #480; endtask
    task high_phase(input bit level, input bit enable);
        // Check at the sampling edge and again before the falling edge.
        if (sda!==level || dut.oe[17]!==enable) $fatal(1,"SDA/OE at rising edge: got %b/%b expected %b/%b",sda,dut.oe[17],level,enable);
        #(high_time-1);
        if (sda!==level || dut.oe[17]!==enable) $fatal(1,"SDA/OE during SCL high");
        #1;
    endtask
    task start_bus;
        if (rated_profile) begin release_sda=1;#(before_rise);scl=1;#(high_time);end
        else begin scl=1;release_sda=1;hold();end
        release_sda=0;#(high_time);scl=0;#(after_fall);endtask
    task stop_bus; scl=0;release_sda=0;#(before_rise);scl=1;#(high_time);release_sda=1;#(high_time);if(dut.oe[17]) $fatal(1,"SDA not released after STOP");endtask
    task send(input reg[7:0] v,input bit ack);
        for(integer i=7;i>=0;i--) begin release_sda=v[i];#(before_rise);scl=1;high_phase(v[i],0);scl=0;#(after_fall);end
        release_sda=1;#(before_rise);scl=1;high_phase(!ack,ack);
        if(dut.oe[17]!==ack || sda!==!ack) $fatal(1,"ACK/OE mismatch byte %h",v);
        scl=0;#(after_fall);
    endtask
    task wr(input reg[7:0] regno,val,input bit accept);
        start_bus();send(8'h84,1);send(regno,1);send(val,accept);stop_bus();
    endtask
    task rd(input reg[7:0] regno,expected);
        reg[7:0] got;
        start_bus();send(8'h84,1);send(regno,1);start_bus();send(8'h85,1);release_sda=1;
        for(integer i=7;i>=0;i--)begin #(before_rise);scl=1;high_phase(expected[i],!expected[i]);got[i]=sda;scl=0;#(after_fall);end
        release_sda=1;#(before_rise);scl=1;high_phase(1,0);scl=0;#(after_fall);stop_bus();
        if(got!==expected) $fatal(1,"read %h expected %h got %h",regno,expected,got);
    endtask
    initial begin
`ifdef RATED_BUS_ONLY
        // Allow reset and settled idle samples even for a slow board oscillator.
        @(negedge clk); reset=1; repeat (3) @(negedge clk);
        reset=0; repeat (3) @(negedge clk);
`else
        #3;reset=1;hold();reset=0;hold();
        start_bus();send(8'h86,0);stop_bus();
        wr(0,0,1);wr(1,1,1);
        if({gpio1,gpio0}!==2'b01 || dut.oe[19:18]!==2'b11) $fatal(1,"GPIO push-pull");
        rd(1,1);
        // The BaoProbe USB 'test' command writes 0,1,2,3,0 with DIR=0.
        for (integer step=0; step<5; step++) begin
            wr(1,{6'b0,step[1:0]},1);
            if ({gpio1,gpio0}!==step[1:0] || dut.oe[19:18]!==2'b11)
                $fatal(1,"BaoProbe step %0d",step);
        end
        wr(0,3,1);
        if(dut.oe[19:18]!==2'b00) $fatal(1,"GPIO not released");
        external_enable=1; wr(2,0,1);rd(2,1);wr(3,255,1);rd(3,8'h20);
`endif
        rated_profile=1;
        for (integer rate=0;rate<2;rate++) begin
            // Low comprises after_fall + before_rise. Nominal SCL periods 10 us and 2.5 us.
            high_time = rate==0 ? 5000 : 1200;
            after_fall = rate==0 ? 1200 : 300;
            before_rise = rate==0 ? 3800 : 1000;
            for(integer phase=0;phase<40;phase++) begin
                @(negedge clk); #(1+phase*(2*`BOARD_CLOCK_HALF_NS)/40);
                rd(3,8'h20); start_bus();send(8'h86,0);stop_bus();
            end
        end
        $display("PASS: 2 SCL rates x 40 starting offsets; ACK, repeated START, data bits, NACK, release");
`ifndef RATED_BUS_ONLY
        $display("PASS: resolved SDA, address NACK, ACK, DIR/OUT/INPUT/ID, BaoProbe output sequence, repeated START and release");
`endif
        $finish;
    end
endmodule
