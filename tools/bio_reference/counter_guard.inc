// Used as a Boolean expression in both the Verilated bridge and the SAT miter.
(check_operand_capture && !ld_rs1 && !ld_rs2)
|| ((!rs1_is_count || (gpio_cycle && ld_rs1 && !trap && upper_or_jump))
    && (!rs2_is_count || (gpio_cycle && ld_rs1 && !trap && (upper_or_jump || immediate))))
