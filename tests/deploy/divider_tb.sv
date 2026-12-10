// Actual portable RTL. Time is varied independently of the reference edge counter.
`timescale 1ns/1ps
module testbench;
  reg reset=0;
  reg tick=0;
  wire output_pin;
  top dut(.reset(reset),.pin16(tick),.pin18(output_pin));
  integer phase=0;
  reg expected=0;
  task check;
    if(dut.oe!==32'h40000 || output_pin!==expected) $fatal(1,"phase=%0d tick=%b output=%b expected=%b oe=%h", phase,tick,output_pin,expected,dut.oe);
  endtask
  task pulse(input integer low_ns,high_ns);
    #(low_ns); check(); tick=1; phase=(phase+1)%4;
    expected=(phase==1 || phase==0); #0.001; check();
    #(high_ns); tick=0; #0.001; check();
  endtask
  initial begin
    #1; reset=1; #1; check(); reset=0;
    for(integer i=0;i<32;i++) pulse(11+i*3,2+i);
    #100000; check(); pulse(1,1); // digital short pulse outside the BIO contract
    reset=1; expected=0; phase=0; #1; check(); reset=0;
    repeat(8) pulse(250000,250000);
    $display("PASS: 41 rising edges, variable phase/dwell, idle, short pulse and reset"); $finish;
  end
endmodule
