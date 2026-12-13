// Numbered DIP views independent of the catalog's role-to-pin mapper.
module CD74HC283E(output p1,input p2,p3,output p4,input p5,p6,p7,p8,output p9,p10,input p11,p12,output p13,input p14,p15,p16);
assign {p9,p10,p13,p1,p4}={1'b0,p12,p14,p3,p5}+{1'b0,p11,p15,p2,p6}+p7;
endmodule
module SN74HC273N(input p1,output p2,input p3,p4,output p5,p6,input p7,p8,output p9,input p10,p11,output p12,input p13,p14,output p15,p16,input p17,p18,output p19,input p20);
reg [7:0] q;
always @(posedge p11 or negedge p1) if (!p1) q<=0; else q<={p18,p17,p14,p13,p8,p7,p4,p3};
assign {p19,p16,p15,p12,p9,p6,p5,p2}=q;
endmodule
module SN74HC175N(input p1,output p2,p3,input p4,p5,output p6,p7,input p8,p9,output p10,p11,input p12,p13,output p14,p15,input p16);
reg [3:0] q;
always @(posedge p9 or negedge p1) if (!p1) q<=0; else q<={p13,p12,p5,p4};
assign {p15,p10,p7,p2}=q;
assign {p14,p11,p6,p3}=~q;
endmodule
module SN74HC157N(input p1,p2,p3,output p4,input p5,p6,output p7,input p8,output p9,input p10,p11,output p12,input p13,p14,p15,p16);
assign {p12,p9,p7,p4}=p15?0:(p1?{p13,p10,p6,p3}:{p14,p11,p5,p2});
endmodule
module SN74HC595N(output p1,p2,p3,p4,p5,p6,p7,input p8,output p9,input p10,p11,p12,p13,p14,output p15,input p16);
reg [7:0] sh,stored;
always @(posedge p11 or negedge p10) if(!p10) sh<=0; else sh<={sh[6:0],p14};
always @(posedge p12) stored<=sh;
assign {p7,p6,p5,p4,p3,p2,p1,p15}=p13?8'bz:stored;
assign p9=sh[7];
endmodule
module SN74HC165N(input p1,p2,p3,p4,p5,p6,output p7,input p8,output p9,input p10,p11,p12,p13,p14,p15,p16);
reg [7:0] sh;
wire gclk=p2|p15;
wire [7:0] parallel={p6,p5,p4,p3,p14,p13,p12,p11};
// Transparent parallel load, then shift on the rising clock with inhibit low.
always @(posedge gclk) if (p1) sh<={sh[6:0],p10};
always @(negedge p1 or parallel) if (!p1) sh<=parallel;
assign p9=sh[7]; assign p7=~sh[7];
endmodule
