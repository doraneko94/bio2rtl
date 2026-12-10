use super::*;
use crate::edge_model::regions::{EdgeKind, ReachRegion};
use crate::semantic_ssa::{
    Condition, Definition, Node, check_reference, events::CanonicalEvent, systemverilog::Design,
};
use sha2::{Digest, Sha256};

#[test]
fn fuse_two_samples_with_opposite_integer_bounds_and_distinct_semantic_outcomes() {
    use EdgeKind::{False, Goto, True};
    fn region(
        name: &str,
        start: usize,
        blocks: &[usize],
        exit: usize,
        edges: &[(usize, usize, EdgeKind)],
    ) -> ReachRegion {
        ReachRegion {
            name: name.into(),
            start_sample: Some(start),
            blocks: blocks.iter().copied().collect(),
            exit_samples: Set::from([exit]),
            terminal_blocks: Set::new(),
            edges: edges
                .iter()
                .map(|&(source, target, kind)| Edge {
                    source,
                    target,
                    kind,
                })
                .collect(),
        }
    }
    let regions = [
        region(
            "start",
            0,
            &[1, 2, 3],
            4,
            &[
                (0, 1, Goto),
                (1, 2, True),
                (1, 3, False),
                (2, 4, Goto),
                (3, 4, Goto),
            ],
        ),
        region(
            "SAMPLE_BB004",
            4,
            &[5, 6],
            0,
            &[(4, 5, True), (4, 6, False), (5, 0, Goto), (6, 0, Goto)],
        ),
    ];
    let model = Model {
        nodes: vec![
            Node::State {
                state_family: "x".into(),
            },
            Node::Const { value: 3.into() },
            Node::Const { value: 5.into() },
            Node::Const { value: 6.into() },
        ],
        branch_conditions: Map::from([
            (
                1,
                Condition {
                    operation: "ULT",
                    lhs: 0,
                    rhs: 1,
                },
            ),
            (
                4,
                Condition {
                    operation: "ULT",
                    lhs: 1,
                    rhs: 0,
                },
            ),
        ]),
        semantic_state_definitions: [(
            "which".into(),
            Definition {
                name: "which".into(),
                block_id: 4,
                incoming: vec![(2, 2), (3, 3)],
            },
        )]
        .into(),
        ..Model::default()
    };
    let events = [CanonicalEvent {
        event_id: "tick".into(),
        region: "start".into(),
        latch: "pin".into(),
        gpio_bit: 0.into(),
        edge: "RISE",
        qualifiers: vec![],
        source_candidates: vec![],
        detector_blocks: Set::from([0]),
        success_targets: Set::from([1]),
    }];
    let regs = Map::from([("x".into(), 3.into())]);
    let design = Design::new(&model, &regs, &regions, &[], &[]).unwrap();
    let defs = Map::new();
    let input = TransitionInputs {
        roles: vec![],
        vector_sites: &[],
        original: &model,
        design: &design,
        definitions: Some(&defs),
        regions: &regions,
        writes: &[],
        events: &events,
        transparent_samples: Set::from([4]),
        effects: Map::new(),
    };
    let outputs = TransitionOutputs {
        event_vector_decision_dag_report: Some("cube".into()),
        dedicated_transition_core_ir: Some("ir".into()),
        ..Default::default()
    };
    let names = regs.into_keys().collect();
    let graphs = Decisions::gather("start", &input, &model, &names, &outputs, None).unwrap();
    let cube = check_reference(
        graphs.decision_report().unwrap(),
        "7cb806c38bb49dc68998633cf58dde3d4abf345162588e000a2df567ac6b928b",
        "b23390d858deddaf89283c76ffdcc06810988c51a683e6e51e5ad28a60467e7b",
    );
    assert_eq!(cube["physical_outcomes"], 2);
    check_reference(
        graphs.sequence_report(&[]).unwrap(),
        "96cc9c09bc09263f75be25cf5e18c06f5eceab25b232ad0c637729563cbcd21b",
        "95e2842c87eaad11f86d39801d026b884848dedd201f3c1dfd0ec557d19d2f24",
    );
    let core = check_reference(
        graphs.feasible_report().unwrap(),
        "b9823eb0a7ead99c3710263d3548db31bec5cabab7b5dece2567fa010dd22388",
        "e7595aeb19586fd142ed7d2a80d2333e0433e13a2a2b0ab68d218f8f847d82c4",
    );
    assert_eq!(core["feasible_paths"], 3);
    let ir = graphs.dedicated_ir(&names).unwrap();
    assert_eq!(
        format!(
            "{:x}",
            Sha256::digest(serde_json::to_vec_pretty(&ir).unwrap())
        ),
        "dd562f315e926acb2bf9e9bc263f6981505aed757d777bbe5c44ff98b7937abb"
    );
}
