`ifndef SAMPLE_PERIOD
`define SAMPLE_PERIOD 128
`endif
`ifndef FIELD_BITS
`define FIELD_BITS 8
`endif
`ifndef PWM_PIN
`define PWM_PIN 24
`endif
`ifdef HAND_REFERENCE
module hand_reference(input time_ref,reset,input [31:0] gpio_sample,output [31:0] data,oe);
`else
module variable_pins(input time_ref,reset,input [31:0] gpio_sample,output ok,early);
    wire [31:0] sync1,sync2,x3,x4,x5,data,oe,pad_data;
    wire [$clog2(`SAMPLE_PERIOD)-1:0] phase;
    sampled_loop target(.time_ref(time_ref),.reset(reset),.gpio_sample(gpio_sample),
        .phase(phase),.sync1(sync1),.sync2(sync2),.x3(x3),.x4(x4),.x5(x5),
        .pad_data(pad_data),.data(data),.oe(oe));
`endif
    reg [$clog2(`SAMPLE_PERIOD)-1:0] slot;
    reg [2*`FIELD_BITS:0] first,second;
    reg [`FIELD_BITS-1:0] current,terminal;
    reg [`FIELD_BITS:0] high;
    reg prepared,published;
    wire [`FIELD_BITS-1:0] selected_period=(current==0)?second[`FIELD_BITS-1:0]:terminal;
    wire [`FIELD_BITS:0] selected_high=(current==0)?second[2*`FIELD_BITS:`FIELD_BITS]:high;
    always @(posedge time_ref or posedge reset) begin
        if(reset) begin
            slot<=0; first<=0; second<=0; current<=0; terminal<=0; high<=0;
            prepared<=0; published<=0;
        end else begin
            slot<=slot==`SAMPLE_PERIOD-1 ? 0 : slot+1'b1; first<=gpio_sample[2*`FIELD_BITS:0]; second<=first;
            if (slot==`SAMPLE_PERIOD-1) begin
                terminal<=selected_period; high<=selected_high;
                prepared<=current<selected_high; published<=prepared;
                current<=current>=selected_period ? 0 : current+1'b1;
            end
        end
    end
`ifdef HAND_REFERENCE
    assign data=({31'b0,published} << `PWM_PIN);
    assign oe=reset ? 0 : (32'd1 << `PWM_PIN);
`else
    assign ok=slot<`SAMPLE_PERIOD && phase==slot && sync1[2*`FIELD_BITS:0]==first && sync2[2*`FIELD_BITS:0]==second
        && x3==current && x4==terminal && x5==high && pad_data[`PWM_PIN]==prepared
        && data[`PWM_PIN]==published && oe==(reset ? 32'b0 : (32'd1 << `PWM_PIN));
    assign early=ok && data[`PWM_PIN]==prepared;
`endif
endmodule
