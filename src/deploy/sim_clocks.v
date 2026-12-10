// Digital clock-buffer models for wrapper simulation only.
module DCCA(input CLKI, CE, output CLKO); assign CLKO=CLKI & CE; endmodule
module BUFG(input I, output O); assign O=I; endmodule
