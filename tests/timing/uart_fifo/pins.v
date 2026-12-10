// Two queues use architectural byte positions. The implementation packs each
// queue into two RV32 registers; the invariant includes every unused tail bit.
module uart_fifo_pins(input time_ref,reset,input [31:0] gpio_sample,output ok,early);
    wire [8:0] phase;
    wire [31:0] sync1,sync2,x1,x2,x3,x4,x5,x6,x7,x8,x9,x10,x11,pad_data,data,oe;
    sampled_loop target(.time_ref(time_ref),.reset(reset),.gpio_sample(gpio_sample),
        .phase(phase),.sync1(sync1),.sync2(sync2),.x1(x1),.x2(x2),.x3(x3),.x4(x4),
        .x5(x5),.x6(x6),.x7(x7),.x8(x8),.x9(x9),.x10(x10),.x11(x11),
        .pad_data(pad_data),.data(data),.oe(oe));
    reg [8:0] slot;
    reg [10:0] first,second;
    wire line=second[0],host_send=second[1],host_read=second[2];
    reg [63:0] txq,rxq,txqn,rxqn;
    reg [3:0] tused,rused,tn,rn;
    reg [9:0] shift,shiftn;
    reg [6:0] left,leftn,age,agen;
    reg armed,armedn,receiving,receivingn;
    reg [7:0] rxbyte,rxbyten,last,lastn;
    reg [14:0] prepared,published;
    reg pushed,popped,overrun,framing;
    always @* begin
        txqn=txq; rxqn=rxq; tn=tused; rn=rused; shiftn=shift; leftn=left;
        agen=age; armedn=armed; receivingn=receiving; rxbyten=rxbyte; lastn=last;
        pushed=0; popped=0; overrun=0; framing=0;
        if(left==0) begin
            shiftn=1;
            if(tused!=0) begin
                shiftn={1'b1,txq[7:0],1'b0}; leftn=79;
                txqn=txq>>8; tn=tused-1'b1;
            end
        end else begin
            if(left[2:0]==0) shiftn=shift>>1;
            leftn=left-1'b1;
        end
        if(host_send && tn<8) begin
            txqn[8*tn+:8]=second[10:3]; tn=tn+1'b1; pushed=1;
        end
        if(host_read && rused!=0) begin
            lastn=rxq[7:0]; rxqn=rxq>>8; rn=rused-1'b1; popped=1;
        end
        if(!receiving) begin
            if(!armed) armedn=line;
            else if(!line) begin receivingn=1; agen=0; armedn=0; end
        end else begin
            agen=age+1'b1;
            if(age==3 && line) begin armedn=1; receivingn=0; end
            if(age>=11 && age<=67 && age[2:0]==3) rxbyten={line,rxbyte[7:1]};
            if(age==75) begin
                receivingn=0; armedn=line;
                if(!line) framing=1;
                else if(rn==8) overrun=1;
                else begin rxqn[rn*8+:8]=rxbyte; rn=rn+1'b1; end
            end
        end
    end
    wire [14:0] report={framing,overrun,popped,pushed,rn!=0,tn==8,shiftn[0],lastn};
    always @(posedge time_ref or posedge reset) begin
        if(reset) begin
            slot<=0; first<=0; second<=0; txq<=0; rxq<=0; tused<=0; rused<=0;
            shift<=1; left<=0; age<=0; armed<=0; receiving<=0; rxbyte<=0; last<=0;
            prepared<=15'h100; published<=15'h100;
        end else begin
            slot<=slot+1'b1; first<={gpio_sample[15:8],gpio_sample[2:0]}; second<=first;
            if(slot==511) begin
                txq<=txqn; rxq<=rxqn; tused<=tn; rused<=rn; shift<=shiftn; left<=leftn;
                age<=agen; armed<=armedn; receiving<=receivingn; rxbyte<=rxbyten; last<=lastn;
                prepared<=report; published<=prepared;
            end
        end
    end
    wire [6:0] rxstate=receiving ? age+7'd2 : {6'd0,armed};
    assign ok=slot==phase && {sync1[15:8],sync1[2:0]}==first &&
        {sync2[15:8],sync2[2:0]}==second && tused<=8 && rused<=8 && left<=79 &&
        (!receiving || (age<=75 && !armed)) && (txq>>(8*tused))==0 && (rxq>>(8*rused))==0 &&
        {x2,x1}==txq && {x4,x3}==rxq && x5==tused && x6==rused && x7==shift &&
        x8==left && x9==rxstate && x10==rxbyte && x11==last &&
        pad_data[30:16]==prepared && data=={1'b0,published,16'd0} &&
        oe==(reset ? 32'd0 : 32'h7fff0000);
    assign early=ok && data[30:16]==prepared;
endmodule
