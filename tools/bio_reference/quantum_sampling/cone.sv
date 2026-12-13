// Alignment of the initialized integer-divider counter with the official clock.
// Reference counts phase in external ACLK edges. A snapped result is observable
// on the very edge that captures the next synchronized input.
module sampling_cone #(parameter PERIOD=256)(input aclk,reset,input [31:0] pins,staged,direction,
    input quanta_halt, output gate_equal, output invariant, output snaps_equal, output tick, output advanced_one_early, output observed_enable);
    wire [23:0] div_counter;
    wire [15:0] div_int_r;
    wire [7:0] div_frac_r;
    wire pen,old_pen,enable; localparam [15:0] divider=PERIOD;
    pio_divider d(.clk(aclk),.reset(reset),.div_int(divider),.div_frac(8'b0),.penable(enable),
        .div_counter(div_counter),.div_int_r(div_int_r),.div_frac_r(div_frac_r),.pen(pen),.old_pen(old_pen));
    wire [3:0] mach_regfifo_rd=0,mach_regfifo_wr=0,regfifo_readable=0,regfifo_writable=0;
    wire stalling_for_event=0,en_sync=1,use_extclk_aclk=0,extclk_selected=0;
    reg quantum,extclk_selected_q,previous_tick,stall;
    always @* begin
        `include "stall.svh"
    end
    always @(posedge aclk) begin
        `include "wake.svh"
        previous_tick <= tick;
    end
    assign gate_equal=quantum==previous_tick && !stall==(!quanta_halt || previous_tick);
    reg [15:0] index;
    always @(posedge aclk) index<=reset || index==PERIOD-1 ? 0 : index+1'b1;
    wire [15:0] ago=index==0 ? PERIOD-1 : index-1'b1;
    wire [15:0] twice=ago==0 ? PERIOD-1 : ago-1'b1;
    assign tick=(index==2%PERIOD);
    assign invariant=index<PERIOD && div_int_r==PERIOD && div_frac_r==0
        && div_counter=={index,8'b0} && pen==(ago<(PERIOD+1)/2)
        && old_pen==(twice<(PERIOD+1)/2) && enable==tick;
    assign observed_enable=enable;
    wire [3:0] penable={3'b0,enable};
    wire [31:0] gpio_in,sync_bypass=0,gpio_out_aclk=staged,gpio_dir_aclk=direction;
    reg [31:0] gpio_in_sync0,gpio_in_sync1,gpio_in_snapped,gpio_out,gpio_dir;
    wire [31:0] gpio_in_cleaned,pad_data,pad_oe,operand_pin;
    wire [31:0] in_invert=0,out_invert=0,oe_invert=0;
    genvar gp; generate for(gp=0;gp<32;gp=gp+1) begin
        `include "pin.svh"
    end endgenerate
    reg [31:0] gpio_in_maybe_snapped;
    wire snap_input_to_quantum=1;
    `include "mux.svh"
    to_operand cpu(
        `include "coreport.svh"
        .observed(operand_pin));
    wire snap_output_to_quantum=1;
    wire [1:0] snap_input_to_which=0,snap_output_to_which=0;
    `include "sync.svh"
    `include "snap.svh"
    reg [31:0] first,second,sampled,published,oe;
    always @(posedge aclk) begin
        first<=pins; second<=first;
        if(tick) begin sampled<=second; published<=staged; oe<=direction; end
    end
    assign snaps_equal=first==gpio_in_sync0 && second==gpio_in_sync1 && sampled==gpio_in_snapped
        && operand_pin==sampled && pad_data==published && pad_oe==oe;
    assign advanced_one_early=enable==(ago==2%PERIOD);
endmodule
module to_operand(input [31:0] gpio_pins, output [31:0] observed); assign observed=gpio_pins; endmodule
