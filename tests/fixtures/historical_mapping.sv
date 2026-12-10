module historical_map_fixture (
  input logic [31:0] gpio_in
);
logic active_run;
logic [1:0] r_corr;
logic r_P03_store;
logic [2:0] r_PCOUNT;
logic r_P07_match66;
logic r_P07_last;
logic [1:0] r_P08;
logic [1:0] r_P11_packed;
logic [1:0] r_P12;
logic [1:0] r_HIST_P13_P14;
logic r_S00;
logic [1:0] r_G_DATA_packed;
logic [2:0] r_G_DIR_packed;
logic sched_H00;
logic sched_PH00;
wire [1:0] d_corr = gpio_in[2] ? ~r_corr : ~(gpio_in[3] ? 2'd1 : r_corr);
wire d_P03_store = (r_P03_store + 1'd1) >> 1;
wire [2:0] d_PCOUNT = ((gpio_in[3] & ~r_PCOUNT) | (~gpio_in[3] & ~r_PCOUNT)) ^ gpio_in[4];
wire d_P07_match66 = gpio_in[5] ? ~r_P07_match66 : ~(gpio_in[6] ? 1'd1 : r_P07_match66);
wire d_P07_match_66 = d_P07_match66;
wire d_P07_last = (r_P07_last + 1'd1) >> 1;
wire [1:0] d_P08 = ((gpio_in[6] & ~r_P08) | (~gpio_in[6] & ~r_P08)) ^ gpio_in[7];
wire [1:0] d_P11_packed = gpio_in[8] ? ~r_P11_packed : ~(gpio_in[9] ? 2'd1 : r_P11_packed);
wire [1:0] d_P12 = (r_P12 + 2'd1) >> 1;
wire [1:0] d_HIST_P13_P14 = ((gpio_in[9] & ~r_HIST_P13_P14) | (~gpio_in[9] & ~r_HIST_P13_P14)) ^ gpio_in[10];
wire d_S00 = gpio_in[11] ? ~r_S00 : ~(gpio_in[12] ? 1'd1 : r_S00);
wire [1:0] d_G_DATA_packed = (r_G_DATA_packed + 2'd1) >> 1;
wire [2:0] d_G_DIR_packed = ((gpio_in[12] & ~r_G_DIR_packed) | (~gpio_in[12] & ~r_G_DIR_packed)) ^ gpio_in[13];
endmodule
