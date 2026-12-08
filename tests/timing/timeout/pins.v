`ifndef SAMPLE_PERIOD
`define SAMPLE_PERIOD 128
`endif
`ifndef FIELD_BITS
`define FIELD_BITS 8
`endif
`ifdef HAND_REFERENCE
module hand_reference(input time_ref,reset,input [31:0] gpio_sample,output [31:0] data,oe);
`else
module timeout_pins(input time_ref,reset,input [31:0] gpio_sample,output ok,early);
    wire [31:0] sync1,sync2,x3,x4,pad_data,data,oe;
    wire [$clog2(`SAMPLE_PERIOD)-1:0] phase;
    sampled_loop target(.time_ref(time_ref),.reset(reset),.gpio_sample(gpio_sample),
        .phase(phase),.sync1(sync1),.sync2(sync2),.x3(x3),.x4(x4),
        .pad_data(pad_data),.data(data),.oe(oe));

`endif
    reg [$clog2(`SAMPLE_PERIOD)-1:0] slot;
    reg [`FIELD_BITS+1:0] first,second;
    reg busy,ack,expired;
    reg [`FIELD_BITS:0] left;
    reg [2:0] published;
    wire [2:0] status={expired,ack,busy};
    wire [`FIELD_BITS+1:0] raw={gpio_sample[7+`FIELD_BITS:8],gpio_sample[1:0]};
    always @(posedge time_ref or posedge reset) begin
        if (reset) begin
            slot<=0; first<=0; second<=0; left<=0;
            busy<=0; ack<=0; expired<=0; published<=0;
        end else begin
            slot<=slot==`SAMPLE_PERIOD-1 ? 0 : slot+1'b1; first<=raw; second<=first;
            if (slot==`SAMPLE_PERIOD-1) begin
                published<=status;
                if (busy) begin
                    if (second[1] || left==1) begin
                        busy<=0; ack<=1; expired<=!second[1]; left<=0;
                    end else left<=left-1'b1;
                end else if (ack) begin
                    if (!second[0]) begin ack<=0; expired<=0; end
                end else if (second[0]) begin
                    busy<=1; left<={1'b0,second[`FIELD_BITS+1:2]}+1'b1;
                end
            end
        end
    end
    wire valid=!(busy && ack) && (!expired || ack)
        && (busy ? left>=1 && left<=(1<<`FIELD_BITS) : left==0);
`ifdef HAND_REFERENCE
    assign data={5'b0,published,24'b0};
    assign oe=reset ? 0 : 32'h07000000;
`else
    assign ok=valid && slot<`SAMPLE_PERIOD && phase==slot && {sync1[7+`FIELD_BITS:8],sync1[1:0]}==first
        && {sync2[7+`FIELD_BITS:8],sync2[1:0]}==second && x3==status
        && x4==(busy ? left-32'd1 : 32'd0) && pad_data[26:24]==status
        && data[26:24]==published && oe==(reset ? 32'b0 : 32'h07000000);
    assign early=ok && data[26:24]==status;
`endif
endmodule
