use bio2rtl::lower::OpKind;
use bio2rtl::state_recovery::{PhiKind, recover};
use bio2rtl::{disassembly, prepare, ssa, ssa_opt};

fn loop_with_branch() -> (ssa::SsaProgram, ssa_opt::Optimized) {
    // Two alternatives assign delta. The merged delta feeds a loop-carried sum.
    let dis = disassembly::parse_listing(
        "0: 1111  li x5,0\n2: 1111  beqz x6,a\n4: 1111  li x7,1\n6: 1111  j c\na: 1111  li x7,2\nc: 1111  add x5,x5,x7\ne: 1111  bnez x5,2\n10: 1111  j 10"
    ).unwrap();
    let ssa = ssa::convert(prepare::prepare(&dis).unwrap(), ssa::Namespace::State).unwrap();
    let opt = ssa_opt::optimize(ssa.program.blocks.clone()).unwrap();
    (ssa, opt)
}

#[test]
fn distinguishes_loop_state_from_a_forward_join_and_detects_self_edges() {
    let (ssa, opt) = loop_with_branch();
    let result = recover(&ssa, &opt.blocks).unwrap();
    let family = result
        .families
        .iter()
        .find(|f| f.base_name == "x5")
        .unwrap();
    assert_eq!(family.members.len(), 1);
    let phi = &result.phi_nodes[family.members[0]];
    assert_eq!(phi.kind, PhiKind::State);
    assert_eq!(phi.block_start, 2);
    assert_eq!(family.initial_values.len(), 1);
    assert_eq!(family.feedback_values.len(), 1);
    assert!(family.initial_values.is_disjoint(&family.feedback_values));
    assert!(
        result
            .phi_nodes
            .iter()
            .any(|p| p.kind == PhiKind::Mux && p.block_start == 12)
    );
    assert!(result.back_edges.iter().any(|e| e.source == e.target));
}

#[test]
fn rejects_dropped_duplicated_and_malformed_phi_inputs() {
    let (ssa, opt) = loop_with_branch();
    for (case, message) in [(0, "disagree"), (1, "duplicate"), (2, "invalid")] {
        let mut blocks = opt.blocks.clone();
        let phi = blocks
            .iter_mut()
            .flat_map(|b| &mut b.ops)
            .find(|op| op.kind == OpKind::Phi)
            .unwrap();
        match case {
            0 => {
                phi.args.pop();
            }
            1 => phi.args.push(phi.args[0].clone()),
            _ => phi.args[0] = "bad".into(),
        }
        assert!(recover(&ssa, &blocks).unwrap_err().contains(message));
    }
}

#[test]
fn traces_loop_control_through_phis_and_stops_at_a_version_zero_input() {
    let (ssa, opt) = loop_with_branch();
    let state = recover(&ssa, &opt.blocks).unwrap();
    let cone = bio2rtl::observable::trace(&opt.blocks, &state).unwrap();
    assert!(cone.live_register_families.contains("x5"));
    assert!(cone.root_values.contains("x6_0"));
    assert!(!cone.live_definition_values.contains("x6_0"));
    assert!(cone.live_values.contains("x6_0"));
    assert!(cone.roots.iter().all(|root| root.kind == OpKind::Branch));

    let mut blocks = opt.blocks;
    let branch = blocks
        .iter_mut()
        .flat_map(|b| &mut b.ops)
        .find(|op| op.kind == OpKind::Branch)
        .unwrap();
    branch.comment = "x20_99 != 0".into();
    assert!(
        bio2rtl::observable::trace(&blocks, &state)
            .unwrap_err()
            .contains("missing observable SSA definition x20_99")
    );
}
