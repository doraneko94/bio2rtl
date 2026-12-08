// Independent frame scoreboard. The shift bank contains the untransmitted
// suffix of the 8N1 frame (including its stop bit).
module uart_tx_pins(input time_ref,reset,input [31:0] gpio_sample,output ok,early);
    wire [31:0] sync1,sync2,x3,x4,x5,x6,pad_data,data,oe;
    wire [9:0] phase;
    sampled_loop dut(.time_ref(time_ref),.reset(reset),.gpio_sample(gpio_sample),
        .sync1(sync1),.sync2(sync2),.phase(phase),.x3(x3),.x4(x4),.x5(x5),.x6(x6),
        .pad_data(pad_data),.data(data),.oe(oe));
    reg [9:0] slot;
    reg [8:0] first,second,frame;
    reg [3:0] left;
    reg line,done;
    reg [1:0] published;
    wire [8:0] raw={gpio_sample[15:8],gpio_sample[0]};
    always @(posedge time_ref or posedge reset) begin
        if(reset) begin
            slot<=0; first<=0; second<=0; frame<=0; left<=0; line<=1; done<=0; published<=1;
        end else begin
            slot<=slot==999 ? 0 : slot+1'b1; first<=raw; second<=first;
            if(slot==999) begin
                published<={done,line};
                if(left!=0) begin
                    left<=left-1'b1;
                    if(left==1) begin line<=1; done<=1; end
                    else begin line<=frame[0]; frame<={1'b0,frame[8:1]}; end
                end else if(done) done<=second[0];
                else if(second[0]) begin frame<={1'b1,second[8:1]}; line<=0; left<=10; end
            end
        end
    end
    assign ok=slot<1000 && left<=10 && slot==phase && x3==left && x4==frame && x5==line && x6==done
        && {sync1[15:8],sync1[0]}==first && {sync2[15:8],sync2[0]}==second
        && pad_data=={14'd0,done,line,16'd0} && data=={14'd0,published,16'd0}
        && oe==(reset ? 0 : 32'h30000);
    assign early=ok && data[17:16]=={done,line};
endmodule
