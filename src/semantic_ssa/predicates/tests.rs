use super::*;
use crate::{
    edge_model::regions::{Edge, EdgeKind, ReachRegion},
    semantic_ssa::{Condition, Node, check_reference, events::CanonicalEvent},
};
#[test]
fn event_proven_predecessors_and_ambiguous_inputs_match_the_python_writers() {
    let model = Model {
        nodes: vec![
            Node::Const { value: 1.into() },
            Node::SemanticState {
                semantic_state_name: "carry".into(),
            },
            Node::Phi {
                phi_block: 4,
                phi_inputs: vec![(2, 0), (3, 1)],
            },
        ],
        branch_conditions: Map::from([(
            4,
            Condition {
                operation: "NE",
                lhs: 2,
                rhs: 0,
            },
        )]),
        ..Model::default()
    };
    let region = ReachRegion {
        name: "loop".into(),
        start_sample: Some(1),
        blocks: Set::from([2, 3, 4]),
        exit_samples: Set::from([5]),
        terminal_blocks: Set::new(),
        edges: [(1, 2), (1, 3), (2, 4), (3, 4), (4, 5)]
            .map(|(source, target)| Edge {
                source,
                target,
                kind: EdgeKind::Goto,
            })
            .into(),
    };
    let events = [("first", 1, 2), ("both", 4, 5)].map(|(id, from, to)| CanonicalEvent {
        event_id: id.into(),
        region: "loop".into(),
        gpio_bit: 7.into(),
        edge: "RISE",
        latch: "carry".into(),
        qualifiers: Vec::new(),
        source_candidates: Vec::new(),
        detector_blocks: Set::from([from]),
        success_targets: Set::from([to]),
    });
    let counts = Map::from([
        ("PHYSICAL_STATE:BB004:NOT_NE(PHI@4,1)", 2),
        ("SEMANTIC_STATE:STATE(carry)=0", 1),
        ("GPIO_LEVEL:GPIO@BB001[7]=1", 1),
        ("OTHER:BB989:NE(x,1)", 1),
        ("OTHER:raw", 1),
    ]);
    let uses = Map::from([("first", counts.clone()), ("both", counts)]);
    let report = check_reference(
        model.event_hardware_predicates(&uses, &events, std::slice::from_ref(&region)),
        "1610796330b279ef1dd873e2625911a1b48a7d74979c5a978abc8fff2644dcb6",
        "52be6e404faa911369262201e493853d1b1c8bdf12cd2e5ad90bd6550f48fc6e",
    );
    assert_eq!(report["phi_inputs_resolved_by_event"], 2);
    assert_eq!(report["phi_inputs_unresolved"], 2);
    use crate::semantic_ssa::{TransitionOutputs, event_classes::Inspect, systemverilog::Design};
    let regions = [region];
    let design = Design::new(&model, &Map::new(), &regions, &[], &[]).unwrap();
    let outputs = TransitionOutputs {
        event_vector_predicate_report: Some("predicates".into()),
        ..Default::default()
    };
    let classes = Inspect {
        region: "loop",
        original: &model,
        design: &design,
        regions: &regions,
        events: &events[1..],
        outputs: &outputs,
    }
    .visit(&model, None)
    .unwrap();
    let sites = ["both", "both", "first"].map(|event| GuardSite {
        register: "flag".into(),
        expression: "set".into(),
        block: 4,
        events: vec![event.into()],
        literals: uses["both"]
            .iter()
            .flat_map(|(&label, &count)| std::iter::repeat_n(label.to_owned(), count))
            .collect(),
    });
    let report = check_reference(
        classes.predicates(&model, &sites).unwrap(),
        "914047390b5e50945a97d38368b1bc60f7dde45e8c6c5fc82bf449098d6a16f9",
        "10ca9a79aa3e197f7d67f320e908fc5d1bc1fbe6de404d0fb1cadc3a2d308c28",
    );
    assert_eq!(report["covered_definition_sites"], 1);
    assert_eq!(report["predicates_with_phi_identity"], 1);
}
