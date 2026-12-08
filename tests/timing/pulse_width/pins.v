// Reference written from the frozen external specification. The additional
// cutpoints are proof observations on the synthesis input to technology mapping.
`ifndef SAMPLE_PERIOD
`define SAMPLE_PERIOD 256
`endif
`ifdef HAND_REFERENCE
module hand_reference(input time_ref,reset,input [31:0] gpio_sample,output [31:0] data,oe);
`else
module meter_pins(input time_ref,reset,input [31:0] gpio_sample,output ok,early);
    wire [$clog2(`SAMPLE_PERIOD)-1:0] phase;
    wire [31:0] sync1,sync2,x3,x4,data,oe,pad_data;
    sampled_loop target(.time_ref(time_ref),.reset(reset),.gpio_sample(gpio_sample),
        .phase(phase),.sync1(sync1),.sync2(sync2),.x3(x3),.x4(x4),
        .pad_data(pad_data),.data(data),.oe(oe));
`endif
    reg [$clog2(`SAMPLE_PERIOD)-1:0] slot;
    reg [7:0] prepared,published;
    reg [3:0] first,second;
    reg [31:0] current,last;
    wire [31:0] result=second[3] ? 0 : (!second[0] && current!=0 ? current : last);
    wire [31:0] chosen=result >> {second[2:1],3'b000};
    always @(posedge time_ref or posedge reset)
        if (reset) begin
            slot<=0; first<=0; second<=0; current<=0; last<=0; prepared<=0; published<=0;
        end else begin
            slot<=slot==`SAMPLE_PERIOD-1 ? 0 : slot+1'b1; first<=gpio_sample[3:0]; second<=first;
            if (slot==`SAMPLE_PERIOD-1) begin
                current<=second[3] || !second[0] ? 0 : (&current ? current : current+32'd1);
                last<=result;
                published<=prepared;
                prepared<=chosen[7:0];
            end
        end
`ifdef HAND_REFERENCE
    assign data={8'b0,published,16'b0};
    assign oe=reset ? 0 : 32'hff0000;
`else
    assign ok=slot<`SAMPLE_PERIOD && phase==slot && sync1[3:0]==first && sync2[3:0]==second
        && x3==current && x4==last && pad_data[23:16]==prepared
        && data[23:16]==published && oe==(reset ? 32'b0 : 32'hff0000);
    assign early=ok && data[23:16]==prepared;
`endif
endmodule
