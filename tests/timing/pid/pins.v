module pid_pins(input time_ref,reset,input [31:0] gpio_sample,output ok,early);
    wire [7:0] phase;
    wire [31:0] sync1,sync2,x3,x4,pad_data,data,oe;
    sampled_loop target(.time_ref(time_ref),.reset(reset),.gpio_sample(gpio_sample),
        .phase(phase),.sync1(sync1),.sync2(sync2),.x3(x3),.x4(x4),
        .pad_data(pad_data),.data(data),.oe(oe));
    reg [7:0] slot;
    reg [17:0] first,second;
    reg signed [8:0] prior,integral;
    reg signed [11:0] prepared,published;
    wire signed [7:0] command=second[7:0], measured=second[15:8];
    wire signed [8:0] error=command-measured;
    wire signed [9:0] accumulated=integral+error;
    wire signed [8:0] bounded=accumulated>10'sd255 ? 9'sd255 :
                              accumulated < -10'sd255 ? -9'sd255 : accumulated[8:0];
    wire signed [11:0] action=error+error+bounded+(error-prior);
    always @(posedge time_ref or posedge reset) begin
        if(reset) begin
            slot<=0; first<=0; second<=0; prepared<=0; published<=0; prior<=0; integral<=0;
        end else begin
            first<=gpio_sample[17:0]; second<=first; slot<=slot+1'b1;
            if(slot==255) begin
                published<=prepared;
                if(second[17]) begin prior<=0; integral<=0; prepared<=0; end
                else if(second[16]) begin prior<=error; integral<=bounded; prepared<=action; end
            end
        end
    end
    wire [8:0] biased_prior=prior+9'd255,biased_integral=integral+9'd255;
    assign ok=phase==slot && sync1[17:0]==first && sync2[17:0]==second &&
        prior!=9'sh100 && integral!=9'sh100 && x3=={23'd0,biased_prior} &&
        x4=={23'd0,biased_integral} && pad_data[31:20]==prepared &&
        data=={published,20'd0} && oe==(reset ? 32'd0 : 32'hfff00000);
    assign early=ok && data[31:20]==prepared;
endmodule
