module adapter(input [3:0] strobe,payload,output official,lowered);
    priority_demux #(.DATAW(1),.LEVELS(4)) a(.stb(strobe),.data_in({payload[0],payload[1],payload[2],payload[3]}),.data_out(official));
    packed_demux #(.DATAW(1),.LEVELS(4)) b(.stb(strobe),.data_in({payload[0],payload[1],payload[2],payload[3]}),.data_out(lowered));
endmodule
