use super::*;
use crate::{
    edge_model::regions::{Edge, EdgeKind},
    semantic_ssa::{TransitionOutputs, check_reference},
};
#[test]
fn distinguish_an_event_from_a_removable_wait_in_any_named_region() {
    let model = Model {
        nodes: vec![Node::Phi {
            phi_block: 3,
            phi_inputs: vec![],
        }],
        expressions: [("value".into(), 0)].into(),
        ..Default::default()
    };
    let regions = [ReachRegion {
        name: "sample".into(),
        start_sample: Some(0),
        blocks: Set::from([1, 2]),
        exit_samples: Set::from([3]),
        terminal_blocks: Set::new(),
        edges: [(0, 1), (0, 2), (1, 3), (2, 3)]
            .map(|(source, target)| Edge {
                source,
                target,
                kind: EdgeKind::Goto,
            })
            .into(),
    }];
    let design = Design::new(
        &model,
        &Map::from([("x".into(), 2.into())]),
        &regions,
        &[],
        &[],
    )
    .unwrap();
    let events = [CanonicalEvent {
        event_id: "edge".into(),
        region: "sample".into(),
        latch: "s".into(),
        edge: "RISE",
        gpio_bit: 0.into(),
        qualifiers: vec![],
        source_candidates: vec![],
        detector_blocks: Set::from([0]),
        success_targets: Set::from([2]),
    }];
    let outputs = TransitionOutputs {
        event_vector_report: Some("v".into()),
        epsilon_transition_report: Some("e".into()),
        wait_poll_elimination_report: Some("w".into()),
        hardware_event_partition_report: Some("p".into()),
        ..Default::default()
    };
    let inspect = Inspect {
        region: "sample",
        original: &model,
        design: &design,
        regions: &regions,
        events: &events,
        outputs: &outputs,
    };
    let classes = inspect.visit(&model, None).unwrap();
    check_reference(
        classes.epsilon().unwrap(),
        "c43b542f491ec2b227a4c4cf094ecd9a066923f1fab1ac08b957749cc92be164",
        "23614e59ef781bf76533ff40ec58a566e9e7420607a5986d3d53fe008fa7c258",
    );
    let report = check_reference(
        classes.waits().unwrap(),
        "f20245ae6e4c5eaa137bf6726687a2227920120d346ff2e25a5541946b19823a",
        "1b5d9c1acbf62f487dc357025f361c6811d7f272a586cff01909d8133a0aef76",
    );
    assert_eq!(report["removable_paths"], 1);
    check_reference(
        classes.partition().unwrap(),
        "2e453a89172d391eee4499659a0af81deb71408b12beb348ba1cbbc6610678ac",
        "70b0551c0d4f021f45f1965bc302a6f8d7a2d54452d0fa4f825508c2798200aa",
    );
    check_reference(
        classes.vectors().unwrap(),
        "9b53890970fe478e18a7fc388f7c2447bec2a2f4e89b0f0889c8eeb491c24a5f",
        "85100ee606ea34c56130d75ff9242b0a32cc27a41d7597248649682bb5fd1121",
    );
}
