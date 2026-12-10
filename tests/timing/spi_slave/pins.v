module spi_slave_pins(input time_ref,reset,input [31:0] gpio_sample,output ok,early);
    wire [7:0] phase;
    wire [31:0] sync1,sync2,x3,x4,x5,x6,x7,x8,pad_data,pad_oe,data,oe;
    sampled_loop target(.time_ref(time_ref),.reset(reset),.gpio_sample(gpio_sample),
        .phase(phase),.sync1(sync1),.sync2(sync2),.x3(x3),.x4(x4),.x5(x5),.x6(x6),
        .x7(x7),.x8(x8),.pad_data(pad_data),.pad_oe(pad_oe),.data(data),.oe(oe));
    reg [7:0] slot,tx,rx,last;
    reg [10:0] first,second;
    reg [3:0] count;
    reg selected,previous;
    reg [9:0] published;
    reg drive;
    wire [9:0] bus={count==8,selected && tx[7],last};
    wire [10:0] raw={gpio_sample[15:8],gpio_sample[2:0]};
    always @(posedge time_ref or posedge reset) begin
        if(reset) begin
            slot<=0; first<=0; second<=0; count<=0; selected<=0; previous<=0;
            tx<=0; rx<=0; last<=0; published<=0; drive<=0;
        end else begin
            slot<=slot==191 ? 0 : slot+1'b1; first<=raw; second<=first;
            if(slot==191) begin
                published<=bus; drive<=selected; previous<=second[1];
                if(second[0]) begin selected<=0; count<=0; end
                else if(!selected) begin
                    selected<=1; count<=0; rx<=0; tx<=second[10:3];
                end else if(count<8 && previous!=second[1]) begin
                    if(!second[1]) tx<={tx[6:0],1'b0};
                    else begin
                        rx<={rx[6:0],second[2]}; count<=count+1'b1;
                        if(count==7) last<={rx[6:0],second[2]};
                    end
                end
            end
        end
    end
    wire [31:0] next_oe={6'b0,1'b1,selected,8'hff,16'b0};
    wire [31:0] published_oe={6'b0,1'b1,drive,8'hff,16'b0};
    // Technology synthesis forwards the eighth input bit directly into the
    // completed byte. Reconstruct all eight architectural bits while selected.
    wire [7:0] received={count==8 && x8[7],x6[6:0]};
    wire fits=!selected || (count==8 ? rx==last : rx<(9'd1<<count));
    assign ok=fits && slot<192 && count<=8 && (selected || count==0) && slot==phase &&
        {sync1[15:8],sync1[2:0]}==first && {sync2[15:8],sync2[2:0]}==second &&
        x3==selected && x4=={previous,1'b0} && x5==tx && x6[6:0]==rx[6:0] && (!selected || received==rx) && x7==count && x8==last &&
        pad_data=={6'b0,bus,16'b0} && pad_oe==next_oe && data=={6'b0,published,16'b0} &&
        oe==(reset ? 0 : published_oe);
    assign early=ok && oe[24]==selected;
endmodule
