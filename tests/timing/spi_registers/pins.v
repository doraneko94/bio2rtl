module spi_register_pins(input time_ref,reset,input [31:0] gpio_sample,output ok,early);
    wire [7:0] phase;
    wire [31:0] sync1,sync2,x1,x2,x3,x4,x5,x6,x7,x8,x9,x10,pad_data,pad_oe,data,oe;
    sampled_loop target(.time_ref(time_ref),.reset(reset),.gpio_sample(gpio_sample),
        .phase(phase),.sync1(sync1),.sync2(sync2),.x1(x1),.x2(x2),.x3(x3),.x4(x4),
        .x5(x5),.x6(x6),.x7(x7),.x8(x8),.x9(x9),.x10(x10),
        .pad_data(pad_data),.pad_oe(pad_oe),.data(data),.oe(oe));
    reg [7:0] slot,command,tx;
    reg [31:0] words;
    reg [6:0] received;
    reg [4:0] count;
    reg [2:0] first,second;
    reg selected,previous,driven,published;
    wire [7:0] octet={received,second[2]};
    always @(posedge time_ref or posedge reset) begin
        if(reset) begin
            slot<=0; command<=0; tx<=0; words<=0; received<=0; count<=0; first<=0;
            second<=0; selected<=0; previous<=0; driven<=0; published<=0;
        end else begin
            slot<=slot+1'b1; first<=gpio_sample[2:0]; second<=first;
            if(slot==255) begin
                published<=tx[7]; driven<=selected; previous<=second[1];
                if(second[0]) begin selected<=0; count<=0; tx<=0; end
                else if(!selected) begin
                    selected<=1; received<=0; command<=0; count<=0; tx<=0;
                end else if(count<16 && previous!=second[1]) begin
                    if(second[1]) begin
                        received<=octet[6:0]; count<=count+1'b1;
                        if(count==7) command<=octet;
                        if(count==15 && command[7:2]==6'b100000)
                            words[command[1:0]*8+:8]<=octet;
                    end else if(count==8) begin
                        if(command[7:2]==0) tx<=words[command[1:0]*8+:8];
                    end else tx<={tx[6:0],1'b0};
                end
            end
        end
    end
    assign ok=slot==phase && sync1[2:0]==first && sync2[2:0]==second && count<=16 &&
        x1==words[7:0] && x2==words[15:8] && x3==words[23:16] && x4==words[31:24] &&
        x5==count && x6==selected && x7=={previous,1'b0} && x8==received && x9==command &&
        x10==tx && pad_data[24]==tx[7] && pad_oe[24]==selected &&
        data=={7'd0,published,24'd0} && oe=={7'd0,(driven && !reset),24'd0};
    assign early=ok && oe[24]==selected;
endmodule
