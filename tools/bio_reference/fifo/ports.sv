// Architectural register buses, before arbitration between cores and the host.
module fifo_ports(input clk, reset_n, wen, ren1, ren2,
    input [5:0] waddr, raddr1, raddr2, input [31:0] wdata,
    input [127:0] bank_data, output ok);
    wire [3:0] rd, wr;
    wire [31:0] written, value1, value2;
    picorv32_regs_bio regs(.clk(clk), .reset_n(reset_n), .wen(wen), .waddr(waddr),
        .wdata(wdata), .ren1(ren1), .ren2(ren2), .raddr1(raddr1), .raddr2(raddr2),
        .rdata1(value1), .rdata2(value2), .regfifo_wdata(written),
        .regfifo_rd(rd), .regfifo_wr(wr), .regfifo_rdata_0(bank_data[31:0]),
        .regfifo_rdata_1(bank_data[63:32]), .regfifo_rdata_2(bank_data[95:64]),
        .regfifo_rdata_3(bank_data[127:96]));
    wire [3:0] checked;
    genvar i;
    generate for (i=0; i<4; i=i+1) begin: bank
        wire first = raddr1 == 16+i;
        wire second = raddr2 == 16+i;
        // The second addressed operand assigns its enable last, even if low.
        wire expected_rd = second ? ren2 : (first && ren1);
        assign checked[i] = (rd[i] == expected_rd) &&
            (wr[i] == (wen && waddr == 16+i)) &&
            (!first || value1 == bank_data[32*i+:32]) &&
            (!second || value2 == bank_data[32*i+:32]);
    end endgenerate
    assign ok = (&checked) && written == wdata;
endmodule
