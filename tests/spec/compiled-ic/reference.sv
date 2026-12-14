// Only used as a proof oracle. Configuration constants and bit permutations
// are generated from the external interface in the test manifest.
module bio_sampled(input clk, restart, sample_enable, input [31:0] sampled_gpio,
                   output reg [31:0] pad_data, output [31:0] pad_oe);
    localparam W = @WIDTH@;
    reg [31:0] previous;
    reg [W-1:0] received, setting, value;
    reg carry;
    wire [31:0] rising = sampled_gpio & ~previous;
    wire [W-1:0] operand = @OPERAND@;
    wire [W:0] total = {1'b0, value} + {1'b0, operand};
    wire [W-1:0] published = @PUBLISHED@;
    assign pad_oe = @OE@;
    always @(posedge clk) begin
        if (restart) begin
            previous <= @PREVIOUS@;
            received <= 0;
            setting <= 0;
            value <= 0;
            carry <= 0;
            pad_data <= 0;
        end else if (sample_enable) begin
            previous <= sampled_gpio;
            pad_data <= @PACK@;
            if (rising[@SHIFT@]) received <= (received << 1) | sampled_gpio[@DATA@];
            if (rising[@STORE@]) setting <= received;
            if (@MAILBOX@) begin
                if (!sampled_gpio[@RUN@]) value <= setting;
                else if (rising[@TICK@]) value <= value << 1;
            end else if (!sampled_gpio[@RUN@]) begin
                value <= 0;
                carry <= 0;
            end else if (rising[@TICK@]) begin
                value <= @CLAMP@ && total[W] ? {W{1'b1}} : total[W-1:0];
                carry <= total[W];
            end
        end
    end
endmodule
