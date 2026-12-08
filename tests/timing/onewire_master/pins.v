module onewire_master_pins(input time_ref,reset,input [31:0] gpio_sample,output ok,early);
    wire [7:0] phase;
    wire [31:0] sync1,sync2,x3,x4,x5,x6,pad_data,pad_oe,data,oe;
    sampled_loop target(.time_ref(time_ref),.reset(reset),.gpio_sample(gpio_sample),
        .phase(phase),.sync1(sync1),.sync2(sync2),.x3(x3),.x4(x4),.x5(x5),.x6(x6),
        .pad_data(pad_data),.pad_oe(pad_oe),.data(data),.oe(oe));
    reg [7:0] tick;
    reg [3:0] first,second;
    reg [8:0] age;
    reg [1:0] command;
    reg done,result;
    reg [1:0] published;
    reg drive;
    wire [8:0] low_ticks=command==0 ? 250 : command==1 ? 32 : 3;
    wire [8:0] slot_ticks=command==0 ? 500 : 35;
    wire pulling=age!=0 && age<=low_ticks;
    always @(posedge time_ref or posedge reset) begin
        if(reset) begin
            tick<=0; first<=0; second<=0; age<=0; command<=0;
            result<=0; done<=0; published<=0; drive<=0;
        end else begin
            tick<=tick==199 ? 0 : tick+1'b1;
            first<=gpio_sample[3:0]; second<=first;
            if(tick==199) begin
                drive<=pulling; published<={result,done};
                if(age!=0) begin
                    if(command==0 && age==286) result<=!second[3];
                    if(command==3 && age==7) result<=second[3];
                    if(age==slot_ticks) begin age<=0; done<=1; end
                    else age<=age+1'b1;
                end else if(done) done<=second[0];
                else if(second[0]) begin command<=second[2:1]; age<=1; end
            end
        end
    end
    wire [31:0] enables=32'h30000 | {28'd0,pulling,3'd0};
    assign ok=tick<200 && age<=slot_ticks && (!done || age==0) && phase==tick &&
        sync1[3:0]==first && sync2[3:0]==second &&
        x3==age && x4==command && x5==done && x6==result &&
        pad_oe==enables && pad_data=={14'd0,result,done,16'd0} &&
        data=={14'd0,published,16'd0} && oe==(reset ? 0 : 32'h30000 | {28'd0,drive,3'd0});
    assign early=ok && drive==pulling;
endmodule
