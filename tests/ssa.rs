use bio2rtl::disassembly::parse_listing as parse;
use bio2rtl::lower::{IrBlock, OpKind};
use bio2rtl::prepare::{Prepared, prepare};
use bio2rtl::ssa::{Namespace, convert};

#[test]
fn join_uses_predecessor_definitions_and_live_in_versions() {
    let dis = parse("0: 1111  beqz x12,8\n2: 1111  li x3,1\n4: 1111  sw x3,0(sp)\n6: 1111  j c\n8: 1111  li x13,2\na: 1111  sw x13,0(sp)\nc: 1111  lw x5,0(sp)\ne: 1111  blt x3,x13,10\n10: 1111  j 10").unwrap();
    let state = convert(prepare(&dis).unwrap(), Namespace::State).unwrap();
    let join = state.program.blocks.iter().find(|b| b.start == 12).unwrap();
    let phis = &join.ops[..3];
    assert!(
        phis.iter()
            .all(|op| op.kind == OpKind::Phi && op.address.is_none())
    );
    assert_eq!(
        phis[0].args,
        ["BB1=stack_main_sp_p0_1", "BB2=stack_main_sp_p0_2"]
    );
    assert_eq!(phis[1].args, ["BB1=x3_1", "BB2=x3_0"]);
    assert_eq!(phis[2].args, ["BB1=x13_0", "BB2=x13_1"]);
    assert_eq!(join.ops[3].args, ["stack_main_sp_p0_3"]);
    assert_eq!(join.ops[4].comment, "signed(x3_2) < signed(x13_2)");
}

#[test]
fn loop_phi_receives_the_version_defined_on_the_back_edge() {
    let dis =
        parse("0: 1111  li x5,0\n2: 1111  addi x5,x5,1\n4: 1111  bnez x5,2\n6: 1111  j 6").unwrap();
    let ssa = convert(prepare(&dis).unwrap(), Namespace::Register).unwrap();
    let ops = &ssa.program.blocks[1].ops;
    assert_eq!(ops[0].args, ["BB0=x5_1", "BB1=x5_3"]);
    assert_eq!(ops[1].args, ["x5_2", "1"]);
    assert_eq!(ops[2].comment, "x5_3 != 0");
    assert_eq!(ssa.immediate_dominators[&1], Some(0));
    assert_eq!(ssa.dominance_frontiers[&1], [1]);
}

#[test]
fn rejects_unreachable_blocks_and_inconsistent_edges() {
    let make_block = |id, predecessors| IrBlock {
        id,
        start: id as u64 * 4,
        ops: vec![],
        predecessors,
        successors: vec![],
    };
    for (preds, message) in [
        (vec![], "unreachable"),
        (vec![0], "inconsistent predecessors"),
    ] {
        let p = Prepared {
            instruction_count: 0,
            cfg_block_count: 2,
            blocks: vec![make_block(0, vec![]), make_block(3, preds)],
        };
        assert!(
            convert(p, Namespace::Register)
                .unwrap_err()
                .contains(message)
        );
    }
}
