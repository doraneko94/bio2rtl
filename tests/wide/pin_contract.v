// Define retained data only by the bytes obtainable from the circuit's own pins.
// Eight parallel read-only probes exist only in the SAT harness.
module read_words(input [`W-1:0] q,output [63:0] value);
    genvar k;
    generate for(k=0;k<8;k=k+1) begin: byte_probe
        wire [31:0] data;
        localparam [31:0] p=(k<<7)|(1<<`REQ);
        step observe(.q(q),.p(p),.byte_out(data));
        assign value[8*k+:8]=data[23:16];
    end endgenerate
endmodule
module pin_contract(input [`W-1:0] q,input [31:0] host,idle_host,output ok);
    wire [31:0] p=host|(1<<`REQ);
    wire [`W-1:0] after_q;
    wire [31:0] response,release_data,release_oe,idle_data,idle_oe,oe;
    step update(.q(q),.p(p),.next_q(after_q),.byte_out(response),.oe(oe));
    gates release_gate(.q(after_q),.p(p & ~(1<<`REQ)),.rst(1'b0),.data(release_data),.oe(release_oe));
    gates idle_gate(.q(after_q),.p(idle_host & ~(1<<`REQ)),.rst(1'b0),.data(idle_data),.oe(idle_oe));
    wire [63:0] before_value,after_value,reset_value;
    read_words before_probe(q,before_value);
    read_words after_probe(after_q,after_value);
    read_words reset_probe(`INITIAL,reset_value);
    wire [31:0] initial_data,initial_oe,held_reset_oe;
    gates boot(.q(`INITIAL),.p(32'b0),.rst(1'b0),.data(initial_data),.oe(initial_oe));
    gates reset_check(.q(q),.p(host),.rst(1'b1),.oe(held_reset_oe));
    wire [31:0] lo=before_value[31:0];
    wire [63:0] updated;
`ifdef COUNT64
    assign updated=before_value+host[1];
`elsif COUNT4X8
    wire [7:0] a=lo[7:0]+host[1],b=lo[15:8]+host[2],c=lo[23:16]+host[3],d=lo[31:24]+host[4];
    assign updated={32'd0,d,c,b,a};
`elsif COUNT32
    wire [31:0] sum=lo+host[1];
    assign updated={32'd0,sum};
`elsif SHIFT32
    assign updated={32'd0,host[1] ? {lo[30:0],host[5]} : lo};
`elsif CRC32
    wire [31:0] crc={lo[30:0],1'b0}^((lo[31]^host[5]) ? 32'h04c11db7 : 32'd0);
    assign updated={32'd0,host[1] ? crc : lo};
`endif
    wire [63:0] expected=host[6] ? 64'b0 : updated;
    wire [7:0] selected=expected >> {host[9:7],3'b000};
    wire [31:0] out_word={8'd1,selected,16'b0};
    assign ok=after_value==expected && reset_value==0
        && held_reset_oe==0 && initial_oe==32'h1ff0000 && (initial_data & initial_oe)==0
        && release_oe==initial_oe && idle_oe==initial_oe && ((idle_data^release_data)&idle_oe)==0
        && oe==initial_oe && (response & oe)==out_word && (release_data & oe)==(out_word & 32'hfeffffff);
endmodule
