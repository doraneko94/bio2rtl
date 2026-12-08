module timeout_fifo_pins(input time_ref,reset,input [31:0] gpio_sample,output ok,early);
    wire [8:0] phase;
    wire [31:0] sync1,sync2,x1,x2,x3,x4,x5,x6,x7,x8,x9,x10,x11,x12,x13,pad_data,data,oe;
    sampled_loop target(.time_ref(time_ref),.reset(reset),.gpio_sample(gpio_sample),
        .phase(phase),.sync1(sync1),.sync2(sync2),.x1(x1),.x2(x2),.x3(x3),.x4(x4),
        .x5(x5),.x6(x6),.x7(x7),.x8(x8),.x9(x9),.x10(x10),.x11(x11),.x12(x12),.x13(x13),
        .pad_data(pad_data),.data(data),.oe(oe));
    reg [8:0] slot;
    reg [20:0] first,second;
    reg [255:0] queue;
    reg [3:0] count;
    reg [1:0] state;
    reg [7:0] remaining;
    reg [31:0] assembly,last;
    reg [10:0] prepared,published;
    wire request=second[10];
    wire pop=(state==1 || (state==0 && request)) && count!=0;
    wire push=second[9] && (count<8 || pop);
    wire [31:0] word=second[8] ? {assembly[23:0],second[7:0]} : assembly;
    wire [31:0] result=pop ? queue[31:0] : last;
    wire [3:0] insertion=count-pop;
    wire [3:0] length=insertion+push;
    wire [1:0] response=pop ? 2 :
        state==0 ? {1'b0,request} : state==1 ? (remaining==0 ? 3 : 1) :
        request ? state : 0;
    wire [10:0] report={result[second[20:19]*8+:8],response==3,response>=2,length==8};
    reg [255:0] updated;
    always @* begin
        updated=pop ? (queue>>32) : queue;
        if(push) updated[32*insertion+:32]=word;
    end
    always @(posedge time_ref or posedge reset) begin
        if(reset) begin
            slot<=0; first<=0; second<=0; queue<=0; count<=0; state<=0; remaining<=0;
            assembly<=0; last<=0; prepared<=0; published<=0;
        end else begin
            slot<=slot+1'b1; first<=gpio_sample[20:0]; second<=first;
            if(slot==511) begin
                published<=prepared; prepared<=report; queue<=updated; count<=length;
                state<=response; assembly<=word; last<=result;
                if(pop) remaining<=0;
                else if(state==0 && request) remaining<=second[18:11];
                else if(state==1 && remaining!=0) remaining<=remaining-1'b1;
            end
        end
    end
    assign ok=phase==slot && sync1[20:0]==first && sync2[20:0]==second && count<=8 &&
        {x8,x7,x6,x5,x4,x3,x2,x1}==queue && x9==count && x10==state && x11==remaining &&
        x12==assembly && x13==last && pad_data[31:21]==prepared &&
        data=={published,21'd0} && oe==(reset ? 32'd0 : 32'hffe00000);
    assign early=ok && data[31:21]==prepared;
endmodule
