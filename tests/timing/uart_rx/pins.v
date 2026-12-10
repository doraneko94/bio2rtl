// The receive state is expressed by bit number and ticks to the next centre.
module uart_rx_pins(input time_ref,reset,input [31:0] gpio_sample,output ok,early);
    wire [31:0] sync1,sync2,x3,x4,x5,x6,data,oe,pad_data;
    wire [6:0] phase;
    sampled_loop dut(.time_ref(time_ref),.reset(reset),.gpio_sample(gpio_sample),
        .sync1(sync1),.sync2(sync2),.phase(phase),.x3(x3),.x4(x4),.x5(x5),.x6(x6),
        .pad_data(pad_data),.data(data),.oe(oe));
    reg [6:0] slot;
    reg first,second;
    reg [3:0] position;
    reg [2:0] delay_count;
    reg [7:0] bits,last;
    reg good,bad;
    reg [9:0] published;
    always @(posedge time_ref or posedge reset) begin
        if(reset) begin
            slot<=0; first<=0; second<=0; position<=11; delay_count<=0;
            bits<=0; last<=0; good<=0; bad<=0; published<=0;
        end else begin
            slot<=slot==124 ? 0 : slot+1'b1; first<=gpio_sample[0]; second<=first;
            if(slot==124) begin
                published<={bad,good,last}; bad<=0; good<=0;
                case(position)
                    11: if(second) position<=0;
                    0: if(!second) begin position<=1; delay_count<=3; end
                    default: if(delay_count!=0) delay_count<=delay_count-1'b1;
                    else if(position==1) begin
                        if(second) position<=0;
                        else begin position<=2; bits<=0; delay_count<=7; end
                    end else if(position<10) begin
                        position<=position+1'b1; bits<={second,bits[7:1]}; delay_count<=7;
                    end else if(second) begin last<=bits; good<=1; position<=0; end
                    else begin bad<=1; position<=11; end
                endcase
            end
        end
    end
    assign ok=slot<125 && position<=11 && slot==phase && sync1[0]==first && sync2[0]==second
        && x3==position && x4==delay_count && x5==bits && x6==last
        && pad_data=={6'd0,bad,good,last,16'd0} && data=={6'd0,published,16'd0}
        && oe==(reset ? 0 : 32'h3ff0000);
    assign early=ok && data[25:16]=={bad,good,last};
endmodule
