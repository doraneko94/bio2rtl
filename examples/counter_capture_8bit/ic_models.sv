// Ideal pin models in ascending physical pin order (TI PDIP).
`timescale 1ns/1ps
module SN74HC393N(input ck1,mr1,output a1,b1,c1,d1,input gnd,
                  output d2,c2,b2,a2,input mr2,ck2,vcc);
    reg [3:0] low,high_bits;
    always @(negedge ck1 or posedge mr1) if (mr1) low<=0; else low<=low+1'b1;
    always @(negedge ck2 or posedge mr2) if (mr2) high_bits<=0; else high_bits<=high_bits+1'b1;
    assign {d1,c1,b1,a1}=low;
    assign {d2,c2,b2,a2}=high_bits;
endmodule
module SN74HC273N(input clr_n,output q0,input d0,d1,output q1,q2,input d2,d3,
                  output q3,input gnd,clk,output q4,input d4,d5,output q5,q6,
                  input d6,d7,output q7,input vcc);
    reg [7:0] q;
    always @(posedge clk or negedge clr_n)
        if(!clr_n) q<=0; else q<={d7,d6,d5,d4,d3,d2,d1,d0};
    assign {q7,q6,q5,q4,q3,q2,q1,q0}=q;
endmodule
module SN74HC04N(input a1,output y1,input a2,output y2,input a3,output y3,input gnd,
                 output y4,input a4,output y5,input a5,output y6,input a6,vcc);
    assign {y1,y2,y3,y4,y5,y6}=~{a1,a2,a3,a4,a5,a6};
endmodule
