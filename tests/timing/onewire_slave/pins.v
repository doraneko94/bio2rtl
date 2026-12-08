module onewire_slave_pins(input time_ref,reset,input [31:0] gpio_sample,output ok,early);
    wire [7:0] phase;
    wire [31:0] sync1,sync2,x1,x2,x3,x4,x5,x6,x7,x8,x9,x10,x11,pad_data,pad_oe,data,oe;
    sampled_loop target(.time_ref(time_ref),.reset(reset),.gpio_sample(gpio_sample),.phase(phase),.sync1(sync1),.sync2(sync2),
        .x1(x1),.x2(x2),.x3(x3),.x4(x4),.x5(x5),.x6(x6),.x7(x7),.x8(x8),.x9(x9),.x10(x10),.x11(x11),
        .pad_data(pad_data),.pad_oe(pad_oe),.data(data),.oe(oe));
    reg [7:0] tick,low_time,elapsed,tx,rx,last;
    reg [2:0] state,position;
    reg tx_mode,sampled_bit,done,pulling,drive;
    reg [9:0] first,second;
    reg [8:0] published;
    wire [9:0] raw={gpio_sample[15:8],gpio_sample[3],gpio_sample[0]};
    wire line=second[1];
    always @(posedge time_ref or posedge reset) begin
        if(reset) begin
            tick<=0; first<=0; second<=0; low_time<=0; elapsed<=0;
            state<=0; position<=0; tx<=0; rx<=0; last<=0; tx_mode<=0;
            sampled_bit<=0; done<=0; pulling<=0; drive<=0; published<=0;
        end else begin
            tick<=tick==199 ? 0 : tick+1'b1; first<=raw; second<=first;
            if(tick==199) begin
                drive<=pulling; published<={last,done};
                if(line) low_time<=0; else if(low_time<240) low_time<=low_time+1'b1;
                if(!line && low_time>=239) begin state<=1; elapsed<=0; position<=0; pulling<=0; end
                else case(state)
                    1: if(line) begin state<=2; elapsed<=0; end
                    2: begin
                        elapsed<=elapsed+1'b1;
                        if(elapsed==14) pulling<=1;
                        if(elapsed==74) begin state<=5; elapsed<=0; pulling<=0; end
                    end
                    5: if(line) state<=3;
                    3: if(!line) begin
                        state<=4; elapsed<=0;
                        if(position==0) begin tx_mode<=second[0]; tx<=second[9:2]; rx<=0;
                            pulling<=second[0] && !second[2]; end
                        else pulling<=tx_mode && !tx[0];
                    end
                    4: begin
                        if(elapsed<26) begin
                            elapsed<=elapsed+1'b1;
                            if(elapsed==11) sampled_bit<=line;
                            if(elapsed==21) pulling<=0;
                        end else if(line) begin
                            state<=3; elapsed<=0; tx<=tx>>1;
                            rx<={sampled_bit,rx[7:1]}; position<=position+1'b1;
                            if(position==7) begin done<=!done; if(!tx_mode) last<={sampled_bit,rx[7:1]}; end
                        end
                    end
                endcase
            end
        end
    end
    wire consistent=state<=5 && ((state==4 && elapsed<=26) || (state==2 && elapsed<75) ||
        ((state==0 || state==1 || state==3 || state==5) && elapsed==0));
    assign ok=consistent && low_time<=240 && tick<200 && phase==tick &&
        {sync1[15:8],sync1[3],sync1[0]}==first && {sync2[15:8],sync2[3],sync2[0]}==second &&
        x1==state && x2==low_time && x3==elapsed && x4==position && x5==tx_mode && x6==tx &&
        // The outgoing bit of the right shift has no storage node. At byte
        // completion bit 0 is taken directly from the former bit 1. Check the
        // complete received byte and every pin through last and published.
        x7[31:1]==rx[7:1] && x8==sampled_bit && x9==last && x10==done && x11==pulling &&
        pad_data=={last,7'd0,done,16'd0} && data=={published[8:1],7'd0,published[0],16'd0} &&
        pad_oe==(32'hff010000 | {28'd0,pulling,3'd0}) &&
        oe==(reset ? 0 : 32'hff010000 | {28'd0,drive,3'd0});
    assign early=ok && drive==pulling;
endmodule
