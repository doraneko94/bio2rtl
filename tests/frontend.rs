use bio2rtl::{disassembly::parse_listing as parse, lower::lower_cfg};

#[test]
fn recovers_alias_address_and_keeps_target_before_fallthrough() {
    let text = "0000 <start>:\n 0: ab cd  LI a0,10\n fifo0: 1234  bnez a0,8 <start+8>\n 4: 11223344  jal 8\n 8: 9876  ret\n";
    let dis = parse(text).unwrap();
    assert_eq!(dis.instructions[0].label.as_deref(), Some("start"));
    assert_eq!(dis.instructions[1].address, 2);
    let blocks = lower_cfg(&dis).unwrap();
    assert_eq!(blocks[0].successors, [2, 1]);
    assert_eq!(blocks[1].successors, [2]);
    assert_eq!(blocks[2].predecessors, [0, 1]);
    assert_eq!(blocks[0].ops[0].dst.as_deref(), Some("x10"));
    assert_eq!(blocks[0].ops[1].comment, "x10 != 0");
}

#[test]
fn rejects_invalid_addresses_and_unresolved_or_unsupported_ops() {
    for source in [
        "header",
        "fifo0: 1234  ret",
        "0: 12345678  ret\n2: 0000  ret",
        "4: 0000  ret\n0004 <alias>:\n4: 0000  ret",
        "0: abc  ret",
    ] {
        assert!(parse(source).is_err(), "{source}");
    }
    for op in ["jalr x1", "bge x0,x1,0", "j x5", "xor x1,x2,x3", "slli x1"] {
        assert!(
            lower_cfg(&parse(&format!("0: 0000  {op}")).unwrap()).is_err(),
            "{op}"
        );
    }
}

#[test]
fn preserves_objdump_comments_and_normalizes_stack_and_gpio_operands() {
    let dis = parse(
        "0: 0000  lw a2,-0004(fp) # foo\n2: 0000  addi x9,x07,-1 # ffff\n4: 0000  mv gpset,a2\n",
    )
    .unwrap();
    let ops = &lower_cfg(&dis).unwrap()[0].ops;
    assert_eq!(ops[0].args, ["x8-4"]);
    assert_eq!(ops[1].args, ["x7", "-1 # ffff"]);
    assert_eq!(ops[2].args, ["x12"]);
}

#[test]
fn promotes_stack_and_clones_each_helper_call_with_its_own_return_edge() {
    let dis = parse(
        "00: 1111  addi sp,sp,-16\n02: 1111  sw a0,8(sp)\n04: 1111  sw a1,0(sp)\n\
         06: 1111  jal 14 <inc>\n08: 1111  lw a0,8(sp)\n0a: 1111  jal 14 <inc>\n\
         0c: 1111  j c\n0014 <inc>:\n14: 1111  addi a0,a0,1\n16: 1111  ret\n",
    )
    .unwrap();
    let ir = bio2rtl::prepare::prepare(&dis).unwrap();
    let blocks = &ir.blocks;
    assert_eq!(ir.instruction_count, 9);
    assert_eq!(ir.cfg_block_count, 4);
    assert_eq!(blocks.len(), 5);
    assert_eq!(blocks[0].ops.len(), 2);
    assert_eq!(blocks[0].ops[1].dst.as_deref(), Some("stack_main_sp_m8"));
    assert_eq!(blocks[1].ops[0].args, ["stack_main_sp_m8"]);
    for (caller, helper, continuation) in [(0, 3, 1), (1, 4, 2)] {
        assert_eq!(blocks[caller].successors, [blocks[helper].id]);
        assert_eq!(blocks[helper].successors, [blocks[continuation].id]);
        assert_eq!(blocks[helper].predecessors, [blocks[caller].id]);
        assert_eq!(blocks[helper].ops.len(), 1);
    }
}

#[test]
fn stack_promotion_requires_the_same_offset_on_all_incoming_paths() {
    fn program(delta: i8) -> String {
        format!(
            "0: 1111  beqz a0,6\n2: 1111  addi sp,sp,-8\n4: 1111  j 8\n\
            6: 1111  addi sp,sp,{delta}\n8: 1111  lw a0,0(sp)\na: 1111  j a\n"
        )
    }
    let equal = bio2rtl::prepare::prepare(&parse(&program(-8)).unwrap()).unwrap();
    assert_eq!(equal.blocks[3].ops[0].args, ["stack_main_sp_m8"]);
    let conflict = bio2rtl::prepare::prepare(&parse(&program(-4)).unwrap()).unwrap_err();
    assert!(conflict.contains("unresolved stack access at 0x8"));
}

#[test]
fn unresolved_memory_and_unsupported_calls_fail_before_ssa() {
    for program in [
        "0: 1111  lw a0,0(a1)",
        "0: 1111  jal 12",
        "0: 1111  jal 0\n2: 1111  j 2",
        "0: 1111  jal 6\n2: 1111  j 2\n6: 1111  jal c\n8: 1111  ret\nc: 1111  ret",
    ] {
        assert!(
            bio2rtl::prepare::prepare(&parse(program).unwrap()).is_err(),
            "{program}"
        );
    }
}
