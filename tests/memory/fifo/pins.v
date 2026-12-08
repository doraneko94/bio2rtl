// Independent eight-word circular store. Controls and data are unconstrained
// on every fabric clock. Both hand mapping and pin proof use this design.
`ifdef HAND_REFERENCE
module hand_reference(input time_ref,reset,input [31:0] gpio_sample,output [31:0] data,oe);
`elsif QUEUE_ORDER
module fifo_order(input time_ref,reset,input [31:0] gpio_sample,input [3:0] rank,output valid,tracked,wrong);
`else
module fifo_pins(input time_ref,reset,input [31:0] gpio_sample,output ok,early);
    wire [8:0] phase;
    wire [31:0] sync1,sync2,x1,x2,x3,x4,x5,x6,x7,x8,x9,x10,x11,x12,x14,pad_data,data,oe;
    sampled_loop target(.time_ref(time_ref),.reset(reset),.gpio_sample(gpio_sample),
        .phase(phase),.sync1(sync1),.sync2(sync2),.x1(x1),.x2(x2),.x3(x3),.x4(x4),
        .x5(x5),.x6(x6),.x7(x7),.x8(x8),.x9(x9),.x10(x10),.x11(x11),.x12(x12),
        .x14(x14),.pad_data(pad_data),.data(data),.oe(oe));
`endif
    reg [8:0] slot;
    reg [12:0] first,second;
    reg [31:0] memory[0:7];
    reg [31:0] staging,last;
    reg [3:0] level;
    reg [2:0] head,tail;
    reg [13:0] prepared,published;
    wire pop=second[12] && level!=0;
    wire push=second[11] && (level!=8 || pop);
    wire [31:0] next_word=second[10] ? {staging[23:0],second[7:0]} : staging;
    wire [31:0] result=pop ? memory[head] : last;
    wire [3:0] next_level=level+push-pop;
    wire [7:0] selected_byte=result >> {second[9:8],3'b000};
    integer i;
    always @(posedge time_ref or posedge reset) begin
        if(reset) begin
            slot<=0; first<=0; second<=0; staging<=0; last<=0;
            level<=0; head<=0; tail<=0; prepared<=0; published<=0;
            for(i=0;i<8;i=i+1) memory[i]<=0;
        end else begin
            slot<=slot+1'b1; first<=gpio_sample[12:0]; second<=first;
            if(slot==511) begin
                staging<=next_word; last<=result; level<=next_level;
                if(pop) head<=head+1'b1;
                if(push) begin memory[tail]<=next_word; tail<=tail+1'b1; end
                published<=prepared; prepared<={push,pop,next_level,selected_byte};
            end
        end
    end
`ifdef HAND_REFERENCE
    assign data={2'b0,published,16'b0};
    assign oe=reset ? 0 : 32'h3fff0000;
`elsif QUEUE_ORDER
    // The independent logical queue is indexed oldest-first. A pop shifts
    // every retained rank by one; an accepted write occupies the new tail.
    wire at_tick=(slot==511);
    wire consume=at_tick && second[12] && level>0;
    wire append=at_tick && second[11] && (level<8 || consume);
    wire [3:0] retained=level-consume;
    wire [2:0] old_index=head+rank[2:0]+consume;
    reg [3:0] rank_q,length_q;
    reg [31:0] expected,result_q;
    always @(posedge time_ref or posedge reset)
        if(reset) begin rank_q<=0; length_q<=0; expected<=0; result_q<=0; end
        else begin
            rank_q<=rank; length_q<=retained+append;
            expected<=rank<retained ? memory[old_index] : next_word;
            result_q<=consume ? memory[head] : last;
        end
    wire [2:0] qaddr=head+rank_q[2:0];
    assign valid=level<=8 && tail==(head+level[2:0] & 3'b111);
    assign tracked=valid && length_q==level && result_q==last
        && (rank_q>=level || expected==memory[qaddr]);
    assign wrong=tracked && (rank_q>=level || expected==memory[qaddr ^ 3'b001]);
`else
    wire [2:0] next_address=head+level[2:0];
    assign ok=level<=8 && tail==next_address && phase==slot && sync1[12:0]==first && sync2[12:0]==second
        && {x8,x7,x6,x5,x4,x3,x2,x1}=={memory[7],memory[6],memory[5],memory[4],memory[3],memory[2],memory[1],memory[0]}
        && x9==head && x10==tail && x11==level && x12==last && x14==staging
        && pad_data[29:16]==prepared && data=={2'b0,published,16'b0}
        && oe==(reset ? 0 : 32'h3fff0000);
    assign early=ok && data[29:16]==prepared;
`endif
endmodule
