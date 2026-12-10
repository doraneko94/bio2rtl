// One generated bank of bio_bdma. The include files contain the pinned RTL's
// APB synchronizers, read/write mux, and the actual instruction RAM pin mapping.
module host #(parameter CHECK_OWNERSHIP=0)(input aclk, psel, penable, pwrite, core_enabled,
            input [9:0] next_address, input [31:0] next_data, next_contents,
            input mem_valid, ext_addr, input [31:0] mem_addr, mem_wdata,
            input [3:0] mem_wstrb, input [31:0] other_data,
            output writing, full_word_matches, reading_word, readback_matches,
            output ownership_matches, output host_write_pending, output cpu_store);
    localparam APW=12, MEM_ADDR_BITS=10;
    reg [31:0] pwdata, contents;
    reg [9:0] word_address;
    always @(posedge aclk) if (!psel) begin
        pwdata <= next_data;
        contents <= next_contents;
        word_address <= next_address;
    end
    wire [11:0] paddr={word_address,2'b0};
    wire en_sync=CHECK_OWNERSHIP && core_enabled;
    wire imem_wr_mode;
    logic [1:0] psel_sync,pwrite_sync,penable_sync;
    logic [31:0] host_mem_wdata_sync[2],host_mem_rdata_capture,host_mem_wdata;
    logic [9:0] host_mem_addr_sync[2],host_mem_addr,ram_addr;
    logic host_mem_wr_d,host_mem_rd,host_mem_wr,host_mem_wr_stb,ram_wr_en;
    logic [3:0] ram_wr_mask;
    logic [31:0] ram_wr_data;
    logic [31:0] ram_rd_data;
    // The independent macro lemma proves this synchronous read rule for the
    // watched address once its word is written. Other addresses are free.
    always_ff @(posedge aclk) ram_rd_data <= reading_word ? contents : other_data;
    `define REGISTER_RAM
    `include "host_logic.svh"
    ram_pins imem(
        `include "ram_ports.svh"
        .writing(writing), .reading_word(reading_word), .matches(full_word_matches),
        .expected_address(word_address), .expected_data(pwdata));
    assign host_write_pending=host_mem_wr_stb;
    assign cpu_store=mem_valid && |mem_wstrb;
    wire local_store=cpu_store && !ext_addr;
    assign ownership_matches=(writing==(en_sync ? local_store : host_mem_wr_stb && (mem_valid || psel_sync[1])))
        && (!writing || (en_sync
                ? {ram_addr,ram_wr_mask,ram_wr_data}=={mem_addr[11:2],mem_wstrb,mem_wdata}
                : {ram_addr,ram_wr_mask,ram_wr_data}=={host_mem_addr,4'hf,host_mem_wdata}));
    wire [3:0] matches_bank;
    genvar bank;
    generate for (bank=0;bank<4;bank=bank+1) begin
        read_mux #(.BANK(bank)) mux(.aclk(aclk), .selected_read(host_mem_rd),
            .selected_capture(host_mem_rdata_capture), .expected(contents), .ok(matches_bank[bank]));
    end
    endgenerate
    assign readback_matches=&matches_bank;
endmodule

module ram_pins(input clk,wr_n,ce_n,input [3:0] wr_mask_n,input [9:0] addr,
                input [31:0] d,expected_data,input [9:0] expected_address,
                output writing,reading_word,matches);
    assign writing=!ce_n && !wr_n;
    assign reading_word=!ce_n && wr_n && addr==expected_address;
    assign matches=addr==expected_address && d==expected_data && wr_mask_n==0;
endmodule
module read_mux #(parameter BANK=0)(input aclk,selected_read,
    input [31:0] selected_capture,expected,output ok);
    wire [3:0] host_mem_rd = {3'b0,selected_read} << BANK;
    wire [31:0] host_mem_rdata_capture[4];
    assign host_mem_rdata_capture[BANK]=selected_capture;
    logic [31:0] host_mem_rdata;
    `include "read_mux.svh"
    assign ok=host_mem_rdata==expected;
endmodule
