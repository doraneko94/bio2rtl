use bio2rtl::lower::{IrBlock, IrOp, OpKind};
use bio2rtl::ssa_opt::optimize;

fn op(kind: OpKind, dst: Option<&str>, args: &[&str]) -> IrOp {
    IrOp {
        kind,
        address: None,
        dst: dst.map(str::to_owned),
        args: args.iter().map(|s| (*s).to_owned()).collect(),
        target: None,
        comment: String::new(),
    }
}

fn block(id: usize, pred: &[usize], succ: &[usize], ops: Vec<IrOp>) -> IrBlock {
    IrBlock {
        id,
        start: 4 * id as u64,
        ops,
        predecessors: pred.to_vec(),
        successors: succ.to_vec(),
    }
}

#[test]
fn rewrites_loop_and_branch_uses_and_keeps_the_predecessors_of_a_nontrivial_phi() {
    use OpKind::*;
    let entry = block(0, &[], &[1], vec![op(Assign, Some("x3_1"), &["x0"])]);
    let mut branch = op(Branch, None, &[]);
    branch.comment = "signed(x3_2) < signed(x5_1)".into();
    let header = block(
        1,
        &[0, 1],
        &[1, 2],
        vec![
            op(Phi, Some("x3_2"), &["BB0=x3_1", "BB1=x3_2"]),
            op(Phi, Some("x5_1"), &["BB0=x3_1", "BB1=x5_2"]),
            op(Add, Some("x5_2"), &["x5_1", "1"]),
            branch,
        ],
    );
    let exit = block(2, &[1], &[], vec![op(GpioSet, None, &["x3_2"])]);
    let result = optimize(vec![entry, header, exit]).unwrap();
    assert_eq!((result.copies_removed, result.trivial_phis_removed), (1, 1));
    assert_eq!(result.blocks[1].ops[0].args, ["BB0=x0", "BB1=x5_2"]);
    assert_eq!(result.blocks[1].ops[2].comment, "signed(x0) < signed(x5_1)");
    assert_eq!(result.blocks[2].ops[0].args, ["x0"]);
}

#[test]
fn removes_dead_arithmetic_in_multiple_rounds_and_keeps_unused_gpio_samples() {
    use OpKind::*;
    let result = optimize(vec![block(
        0,
        &[],
        &[],
        vec![
            op(GpioRead, Some("x8_1"), &[]),
            op(Add, Some("x9_1"), &["stack_main_sp_m4_0", "1"]),
            op(And, Some("x10_1"), &["x9_1", "3"]),
        ],
    )])
    .unwrap();
    assert_eq!((result.dead_operations_removed, result.iterations), (2, 4));
    assert_eq!(result.operations_after, 1);
    assert_eq!(result.blocks[0].ops[0].kind, GpioRead);
    assert_eq!(result.preserved_before, result.preserved_after);
}

#[test]
fn rejects_duplicate_and_missing_definitions_even_when_dead() {
    use OpKind::*;
    let duplicate = vec![
        op(Assign, Some("x8_1"), &["x1_0"]),
        op(Assign, Some("x8_1"), &["x2_0"]),
    ];
    let missing = vec![op(Add, Some("x9_1"), &["stack_main_sp_m4_3", "3"])];
    for (ops, expected) in [
        (duplicate, "duplicate SSA definition x8_1"),
        (missing, "undefined SSA value stack_main_sp_m4_3"),
    ] {
        let error = optimize(vec![block(0, &[], &[], ops)]).unwrap_err();
        assert!(error.contains(expected), "{error}");
    }
}
