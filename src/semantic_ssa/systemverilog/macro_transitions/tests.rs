use super::*;
use crate::{lower::OpKind, semantic_ssa::check_reference};
#[test]
fn classify_control_updates_with_nonempty_projection() {
    let state = |name: &str| Expr::State {
        state_family: name.into(),
    };
    let add = |a, b| Expr::Op {
        operation: OpKind::Add,
        args: vec![a, b],
    };
    let expressions = [
        Expr::Const { value: 1.into() },
        state("x"),
        add(state("u"), add(state("v"), state("w"))),
        Expr::Gpio {
            gpio_value: "pin".into(),
        },
        Expr::Semantic {
            semantic_value: "s".into(),
        },
    ];
    let control = Map::from([
        (vec![0, 0], 1),
        (vec![1, 2], 1),
        (vec![3, 0], 1),
        (vec![0, 4], 1),
        (vec![0, 5], 1),
    ]);
    let event = CanonicalEvent {
        event_id: "P".into(),
        region: "loop".into(),
        gpio_bit: 0.into(),
        latch: "pin".into(),
        edge: "RISE",
        qualifiers: vec![],
        source_candidates: vec![],
        detector_blocks: Set::from([0]),
        success_targets: Set::from([1]),
    };
    let outcomes = Outcomes {
        registers: &["flag".into(), "mode".into()],
        control_bits: 3,
        expressions: expressions.iter().collect(),
        rows: vec![Event {
            event: &event,
            complete: Default::default(),
            liveness: Default::default(),
            truncated: false,
            edges: Set::from([(0, 1)]),
            paths: 5,
            full: control.keys().cloned().collect(),
            control,
        }],
        widths: &Widths::default(),
    };
    let report = check_reference(
        outcomes.control_report().unwrap(),
        "92c566ff8d0391cc751720be3a19d8761baa5730fd88835627616291c0b54d78",
        "a9ccdfdb1b656f1d4414a44dd0bc63b9a934526249f5d144e6669537c58670e8",
    );
    assert_eq!(report["source_dependency_registers"], json!(["w", "x"]));
    check_reference(
        outcomes.macro_report().unwrap(),
        "b5ecdbeccc6216de0b296f22327306949a799060e2e0d4f75f006062b8ea99ce",
        "3cbe7c6c2dac3044aea795ee705c12c6665032d82ede20380634879ad011b40f",
    );
}

#[test]
fn distinguish_branch_local_writes_and_path_selected_gpio_values() {
    use crate::edge_model::regions::{Edge, EdgeKind, ReachRegion};
    use crate::semantic_ssa::{Condition, Definition, Model, Node};
    let state = |n: &str| Node::State {
        state_family: n.into(),
    };
    let mut model = Model {
        nodes: vec![
            Node::Const { value: 0.into() },
            state("flag"),
            state("mode"),
            Node::Phi {
                phi_block: 3,
                phi_inputs: vec![(1, 1), (2, 2)],
            },
            Node::Phi {
                phi_block: 11,
                phi_inputs: vec![(10, 2)],
            },
        ],
        gpio_arguments: vec![(3, 0, 3), (3, 1, 4)],
        ..Model::default()
    };
    model.semantic_states.insert("s".into());
    model.semantic_state_definitions.insert(
        "s".into(),
        Definition {
            name: "s".into(),
            block_id: 4,
            incoming: vec![(3, 3)],
        },
    );
    model.branch_conditions.insert(
        1,
        Condition {
            operation: "EQ",
            lhs: 1,
            rhs: 0,
        },
    );
    let regions = [ReachRegion {
        name: "loop".into(),
        start_sample: Some(0),
        blocks: Set::from([1, 2, 3]),
        exit_samples: Set::from([4]),
        terminal_blocks: Set::new(),
        edges: [(0, 1), (0, 2), (1, 3), (2, 3), (3, 4)]
            .map(|(source, target)| Edge {
                source,
                target,
                kind: EdgeKind::Goto,
            })
            .into(),
    }];
    let zero = Expr::Const { value: 0.into() };
    let definitions = Map::from([
        (
            1,
            vec![
                ("flag".into(), zero.clone()),
                (
                    "mode".into(),
                    Expr::State {
                        state_family: "flag".into(),
                    },
                ),
            ],
        ),
        (2, vec![("mode".into(), zero)]),
    ]);
    let mut design = Design::new(
        &model,
        &Map::from([("flag".into(), 1.into()), ("mode".into(), 2.into())]),
        &regions,
        &[],
        &[],
    )
    .unwrap();
    design
        .effects
        .insert(3, vec![(OpKind::GpioSet, 3), (OpKind::GpioDirSet, 4)]);
    let events =
        [("all", 3, 4), ("left", 0, 1), ("absent", 8, 9)].map(|(name, from, to)| CanonicalEvent {
            event_id: name.into(),
            region: "loop".into(),
            latch: "pin".into(),
            gpio_bit: 0.into(),
            edge: "RISE",
            qualifiers: vec![],
            source_candidates: vec![],
            detector_blocks: Set::from([from]),
            success_targets: Set::from([to]),
        });
    let outcomes = design.event_outcomes(
        &events,
        &[],
        EventReports {
            macro_transitions: false,
            control: false,
            complete: true,
            liveness: Some(&definitions),
        },
    );
    check_reference(
        outcomes.complete_report().unwrap(),
        "0f3844a3123372ba922181c69a9b2c43bb0cb2b99af1f75d78ea75d03d980d0b",
        "3b9307b75ff66e222c6133a9df9623cd42e44ad2f9b40fa58e1d0ecee1a43e11",
    );
    check_reference(
        outcomes.liveness_report().unwrap(),
        "021292541bb444f947713e669c6ef0efff8bc3e174b6e729415e9d470febb900",
        "28ab0b4a1f43b6ad87834325e39ccca5272e6302b1115479e1a3476a815f18ee",
    );
}
