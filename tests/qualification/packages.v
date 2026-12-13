// Pin numbers follow the PDIP top views. Each package connects to a distinct port.
module SN74HC161N(input p1,p2,p3,p4,p5,p6,p7,p8,p9,p10,
    output p11,p12,p13,p14,p15,input p16);
reg [3:0] q;
always @(posedge p2 or negedge p1)
    if(!p1) q<=0; else if(!p9) q<={p6,p5,p4,p3}; else if(p7 && p10) q<=q+1'b1;
assign {p11,p12,p13,p14}=q;
assign p15=p10 && (&q);
endmodule
module CD74HC85E(input p1,p2,p3,p4,output p5,p6,p7,input p8,p9,p10,p11,p12,p13,p14,p15,p16);
wire [3:0] a={p15,p13,p12,p10},b={p1,p14,p11,p9};
assign {p7,p6,p5}=a==b?{p2,p3,p4}:{a<b,1'b0,a>b};
endmodule
module SN74HC175N(input p1,output p2,p3,input p4,p5,output p6,p7,input p8,p9,
    output p10,p11,input p12,p13,output p14,p15,input p16);
reg [3:0] q;
always @(posedge p9 or negedge p1) if(!p1) q<=0; else q<={p13,p12,p5,p4};
assign {p15,p10,p7,p2}=q;
assign {p14,p11,p6,p3}=~q;
endmodule
module SN74HC595N(output p1,p2,p3,p4,p5,p6,p7,input p8,output p9,input p10,p11,p12,p13,p14,output p15,input p16);
reg [7:0] shift,store;
always @(posedge p11 or negedge p10) if(!p10) shift<=0; else shift<={shift[6:0],p14};
always @(posedge p12) store<=shift;
assign p9=shift[7];
assign {p7,p6,p5,p4,p3,p2,p1,p15}=p13?8'bz:store;
endmodule
module SN74HC04N(input p1,output p2,input p3,output p4,input p5,output p6,input p7,output p8,input p9,output p10,input p11,output p12,input p13,p14);
assign {p2,p4,p6,p8,p10,p12}=~{p1,p3,p5,p9,p11,p13};
endmodule
module SN74HC08N(input p1,p2,output p3,input p4,p5,output p6,input p7,output p8,input p9,p10,output p11,input p12,p13,p14);
assign {p3,p6,p8,p11}={p1&p2,p4&p5,p9&p10,p12&p13};
endmodule
