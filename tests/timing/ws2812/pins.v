module ws2812_pins(input time_ref,reset,input [31:0] gpio_sample,output ok,early);
    wire [7:0] phase;
    wire [31:0] sync1,sync2,x3,x4,x5,x6,pad_data,data,oe;
    sampled_loop target(.time_ref(time_ref),.reset(reset),.gpio_sample(gpio_sample),.phase(phase),.sync1(sync1),.sync2(sync2),
        .x3(x3),.x4(x4),.x5(x5),.x6(x6),.pad_data(pad_data),.data(data),.oe(oe));
    reg [7:0] tick;
    reg [24:0] first,second;
    reg [23:0] color;
    reg [4:0] left;
    reg [2:0] state;
    reg [9:0] guard;
    reg [1:0] published;
    wire [1:0] pins={state==6,state==2 || (state==3 && color[23])};
    wire [24:0] raw={gpio_sample[31:8],gpio_sample[0]};
    always @(posedge time_ref or posedge reset) begin
        if(reset) begin
            tick<=0; first<=0; second<=0; color<=0; left<=0; state<=0; guard<=0; published<=0;
        end else begin
            tick<=tick==130 ? 0 : tick+1'b1; first<=raw; second<=first;
            if(tick==130) begin
                published<=pins;
                case(state)
                    0: if(second[0]) begin color<=second[24:1]; left<=24; guard<=808; state<=1; end
                    1,5: begin guard<=guard-1'b1; if(guard==1) state<=state==1 ? 2 : 6; end
                    2: state<=3;
                    3: state<=4;
                    4: begin color<=color<<1; left<=left-1'b1;
                        if(left==1) begin state<=5; guard<=808; end else state<=2; end
                    6: if(!second[0]) state<=0;
                endcase
            end
        end
    end
    wire active=state>=1 && state<=4;
    assign ok=tick<131 && state<=6 && left<=24 && active==(left!=0) &&
        guard<=808 && ((state==1 || state==5)==(guard!=0)) &&
        tick==phase && {sync1[31:8],sync1[0]}==first && {sync2[31:8],sync2[0]}==second &&
        x3==state && x4=={color,8'b0} && x5==left && x6==guard &&
        pad_data=={29'd0,pins,1'b0} && data=={29'd0,published,1'b0} && oe==(reset ? 0 : 6);
    assign early=ok && published==pins;
endmodule
