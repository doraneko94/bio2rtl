// Mode 0 scoreboard. count tracks unconsumed rising-edge samples.
// Hold the last MOSI bit through the trailing low half of the frame.
module spi_master_pins(input time_ref,reset,input [31:0] gpio_sample,output ok,early);
    wire [7:0] phase;
    wire [31:0] sync1,sync2,x3,x4,x5,x6,x7,pad_data,data,oe;
    sampled_loop target(.time_ref(time_ref),.reset(reset),.gpio_sample(gpio_sample),
        .phase(phase),.sync1(sync1),.sync2(sync2),.x3(x3),.x4(x4),.x5(x5),.x6(x6),
        .x7(x7),.pad_data(pad_data),.data(data),.oe(oe));
    reg [7:0] slot,tx,rx,last;
    reg [9:0] first,second;
    reg [3:0] remaining;
    reg selected,sclk,ack;
    reg [11:0] published;
    wire [9:0] raw={gpio_sample[15:8],gpio_sample[1:0]};
    wire [11:0] bus={ack,!selected,selected && tx[7],sclk,last};
    always @(posedge time_ref or posedge reset) begin
        if(reset) begin
            slot<=0; first<=0; second<=0; tx<=0; rx<=0; last<=0;
            remaining<=0; selected<=0; sclk<=0; ack<=0; published<=12'h400;
        end else begin
            slot<=slot==191 ? 0 : slot+1'b1; first<=raw; second<=first;
            if(slot==191) begin
                published<=bus;
                if(!selected) begin
                    if(ack) ack<=second[0];
                    else if(second[0]) begin
                        selected<=1; tx<=second[9:2]; rx<=0; remaining<=8;
                    end
                end else if(!remaining) begin
                    selected<=0; last<=rx; ack<=1;
                end else if(!sclk) sclk<=1;
                else begin
                    rx<={rx[6:0],second[1]};
                    sclk<=0; remaining<=remaining-1'b1;
                    if(remaining>1) tx<={tx[6:0],1'b0};
                end
            end
        end
    end
    wire valid=remaining<=8 && !(selected && ack) && (!sclk || (selected && remaining!=0))
        && (selected || remaining==0);
    wire [2:0] state=selected ? (!remaining ? 3 : (sclk ? 2 : 1)) : (ack ? 4 : 0);
    assign ok=valid && slot<192 && slot==phase && x3==state && x4==tx && x5==rx &&
        x6==remaining && x7==last && {sync1[15:8],sync1[1:0]}==first &&
        {sync2[15:8],sync2[1:0]}==second && pad_data=={4'd0,bus,16'd0} &&
        data=={4'd0,published,16'd0} && oe==(reset ? 32'd0 : 32'h0fff0000);
    assign early=ok && data[27:16]==bus;
endmodule
