// Independent signed arithmetic and accepted-sample delay line.
module fir_pins(input time_ref,reset,input [31:0] gpio_sample,output ok,early);
    wire [7:0] phase;
    wire [31:0] sync1,sync2,x3,x4,pad_data,data,oe;
    sampled_loop target(.time_ref(time_ref),.reset(reset),.gpio_sample(gpio_sample),
        .phase(phase),.sync1(sync1),.sync2(sync2),.x3(x3),.x4(x4),
        .pad_data(pad_data),.data(data),.oe(oe));
    reg [7:0] slot;
    reg [9:0] first,second,prepared,published;
    reg signed [7:0] last,older;
    wire signed [7:0] current=second[7:0];
    wire signed [9:0] sum=current + last + last + older;
    always @(posedge time_ref or posedge reset) begin
        if(reset) begin
            slot<=0; first<=0; second<=0; prepared<=0; published<=0; last<=0; older<=0;
        end else begin
            first<=gpio_sample[9:0]; second<=first;
            slot<=slot==191 ? 0 : slot+1'b1;
            if(slot==191) begin
                published<=prepared;
                if(second[9]) begin last<=0; older<=0; prepared<=0; end
                else if(second[8]) begin older<=last; last<=current; prepared<=sum; end
            end
        end
    end
    assign ok=slot<192 && phase==slot && sync1[9:0]==first && sync2[9:0]==second
        && x3=={24'd0,last ^ 8'h80} && x4=={24'd0,older ^ 8'h80}
        && pad_data[25:16]==prepared && data=={6'd0,published,16'd0}
        && oe==(reset ? 32'd0 : 32'h03ff0000);
    assign early=ok && data[25:16]==prepared;
endmodule
