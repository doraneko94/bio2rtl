// Independent specification. All 64 retained data bits and the selected output
// byte are compared after every sample, including maximum-length counts.
module meter_data(input commit,initialize,input [31:0] pins,output ok,wrong_byte);
    wire [31:0] count,last,pad;
    bio_word_state dut(.commit(commit),.initialize(initialize),.x7(pins),
        .state_x3(count),.state_x4(last),.state_x5(pad));
    reg [31:0] expected_count, expected_last, expected_pad;
    wire [31:0] completed = pins[3] ? 0 :
        (!pins[0] && expected_count!=0 ? expected_count : expected_last);
    wire [31:0] selected = completed >> {pins[2:1],3'b000};
    always @(posedge commit) begin
        expected_count <= initialize || pins[3] || !pins[0] ? 0 :
            (&expected_count ? expected_count : expected_count+32'd1);
        expected_last <= initialize ? 0 : completed;
        expected_pad <= initialize ? 0 : {8'h00,selected[7:0],16'h0000};
    end
    assign ok={count,last,pad}=={expected_count,expected_last,expected_pad};
    assign wrong_byte=ok && !pad[23];
endmodule
