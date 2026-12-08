use super::*;
use crate::semantic_ssa::Condition;
use serde_json::json;

#[test]
fn unsampled_startup_preserves_terminal_effects_and_promotes_an_unbound_phi() {
    let mut model = Model {
        nodes: vec![
            Node::Const { value: 0.into() },
            Node::Const { value: 1.into() },
            Node::Phi {
                phi_block: 17,
                phi_inputs: vec![(4, 0), (5, 1)],
            },
        ],
        ..Model::default()
    };
    model.branch_conditions.insert(
        0,
        Condition {
            operation: "EQ",
            lhs: 2,
            rhs: 0,
        },
    );
    let region:ReachRegion=serde_json::from_value(json!({"name":"ENTRY","start_sample":null,"blocks":[0,1,2],
        "terminal_blocks":[1,2],"exit_samples":[],"edges":[{"source":0,"target":1,"kind":"TRUE"},{"source":0,"target":2,"kind":"FALSE"}]})).unwrap();
    let regions = [region];
    let mut input: Input = serde_json::from_value(
        json!({"events":[],"transparent_samples":[],"definitions":{},
        "effects":{"2":[["GPIO_SET","expression"]]}}),
    )
    .unwrap();
    let regs = Set::new();
    let definitions = DefinitionWrites::new();
    let polling = polling::recover(&model, &regions, &Set::new(), None).unwrap();
    let report = run(&model, &regions, &definitions, &regs, &input, &polling).unwrap();
    assert_eq!(report.data["completed_transitions"], 2);
    assert_eq!(report.data["explored_symbolic_states"], 3);
    assert_eq!(report.data["complete_outcomes"], 2);
    assert_eq!(report.data["transition_phi_states"], 1);
    assert_eq!(
        report.data["transition_phi_state_rows"][0]["state"],
        "transition_state_0"
    );
    assert_eq!(
        report.data["transition_rows"][0]["terminal_completion"],
        true
    );
    assert_eq!(
        report.data["transition_rows"][0]["gpio_effects"][0]["kind"],
        "GPIO_SET"
    );
    assert_eq!(
        report.data["transition_rows"][0]["constraints"][0]["predicate"],
        "('EQ', ('HW_TRANSITION_STATE', 'transition_state_0'), ('CONST', 0))"
    );
    input.max_states = 2;
    assert_eq!(
        run(&model, &regions, &definitions, &regs, &input, &polling)
            .err()
            .as_deref(),
        Some("feasible symbolic executor state limit reached")
    );
}

#[test]
fn contradictory_integer_bounds_are_detected_in_either_operand_order() {
    let state = Symbol::State("counter".into());
    let constant = Symbol::Const(5.into());
    let less = Predicate::new("ULT", state.clone(), constant.clone());
    let greater = Predicate::new("ULT", constant, state);
    let mut constraints = Constraints::default();
    assert!(constraints.assume(&less, true));
    assert!(!constraints.assume(&greater, true));
}

#[test]
fn event_branches_and_variable_shifts_follow_rv32_signedness() {
    let neg = Symbol::Const((-1).into());
    let zero = Symbol::Const(0.into());
    let max = Symbol::Const(u32::MAX.into());
    assert_eq!(Predicate::new("EQ", neg.clone(), max).known(), Some(true));
    assert_eq!(
        Predicate::new("ULT", neg.clone(), zero.clone()).known(),
        Some(false)
    );
    assert_eq!(
        Predicate::new("NOT_SLT", neg.clone(), zero).known(),
        Some(false)
    );
    let shift = Symbol::Op(OpKind::Shr, vec![neg, Symbol::Const(63.into())]);
    assert_eq!(shift.folded().json(), json!(["CONST", 1]));
}

#[test]
fn stored_phi_uses_its_actual_predecessor() {
    let model = Model {
        nodes: vec![
            Node::Const { value: 29.into() },
            Node::SemanticState {
                semantic_state_name: "prior".into(),
            },
            Node::Phi {
                phi_block: 7,
                phi_inputs: vec![(4, 0), (5, 1)],
            },
        ],
        expressions: [("value".into(), 2)].into_iter().collect(),
        ..Model::default()
    };
    let resolver = Resolver::new(&model, &Set::new());
    let value = Symbol::HardwareValue("value".into());
    assert_eq!(
        resolver.stored_value(&value, &Map::from([(7, 4)])).json(),
        json!(["CONST", 29])
    );
    assert_eq!(
        resolver.stored_value(&value, &Map::from([(7, 5)])).json(),
        json!(["HW_STATE", "prior"])
    );
    assert_eq!(
        resolver.stored_value(&value, &Map::new()).json(),
        json!(["HW_VALUE", "value"])
    );
}
