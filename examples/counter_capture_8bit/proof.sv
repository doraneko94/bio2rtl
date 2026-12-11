// Independent specification for the machine-assembled program.S. Register
// correspondence comes from its architectural operands. All inputs, the
// running count, held value and prior input levels are arbitrary.
module counter_step_proof(input [7:0] count, held, input [2:0] level,
    input prev_count, prev_capture, input [607:0] other_state, input [31:0] other_pads, output ok);
    wire [607:0] old_state, next_state;
    wire [31:0] sample = (other_pads & ~32'he) | {28'b0, level, 1'b0};
    wire [31:0] hist = {29'b0,prev_capture,prev_count,1'b0};
    assign old_state = {other_state[607:320], 24'b0,held,24'b0,count,
                        other_state[255:224], (other_state[223:192] & ~32'd6) | hist,
                        other_state[191:0]};
    bio_cut_step step({sample,old_state},next_state);
    wire fall_count = prev_count && !level[0];
    wire rise_capture = !prev_capture && level[1];
    wire [7:0] q = level[2] ? 8'd0 : count + {7'b0,fall_count};
    wire [7:0] value = level[2] ? 8'd0 : rise_capture ? q : held;
    wire [31:0] data = {4'b0,value[7:6],1'b0,value[5:4],3'b0,value[3:0],16'b0};
    assign ok = next_state[8*32+:32] == q && next_state[9*32+:32] == value
        && (next_state[6*32+:32] & 32'd6) == (sample & 32'd6)
        && next_state[16*32+:32] == data && next_state[17*32+:32] == 32'h0d8f0000;
endmodule
