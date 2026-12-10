use super::super::Facts;
use super::*;
use crate::edge_model::{
    DefinitionWrites, Expr,
    structure::{behavior::Rule, classify},
};
use crate::semantic_ssa::check_reference;

#[test]
fn all_occurrences_must_share_one_event_and_missing_write_guards_are_retained() {
    let expr = Expr::Const { value: 1.into() };
    let pattern = classify("alpha", &expr);
    let registers = Map::new();
    let rules = [
        ("alpha", vec![(4, 5), (7, 8)]),
        ("beta", vec![(7, 8), (9, 10)]),
        ("delta", vec![(4, 5)]),
        ("omega", vec![(9, 10)]),
    ]
    .into_iter()
    .map(|(name, edges)| {
        (
            name,
            vec![Rule {
                expression: &expr,
                pattern: &pattern,
                key: expr.python_key(),
                edges,
            }],
        )
    })
    .collect();
    let behavior = Behavior {
        registers: &registers,
        rules,
        writes: 6,
    };
    let assignments =
        DefinitionWrites::from([(3, vec![("alpha".into(), Expr::Const { value: 1.into() })])]);
    let defs = DefinitionSites::new(&assignments);
    let events = ["first", "second"].map(|name| CanonicalEvent {
        event_id: name.into(),
        gpio_bit: 17.into(),
        edge: "RISE",
        region: String::new(),
        latch: String::new(),
        qualifiers: Vec::new(),
        detector_blocks: Set::new(),
        success_targets: Set::new(),
        source_candidates: Vec::new(),
    });
    // The reference chooses the last context by region for an edge in two regions.
    let edges = Edges::from([
        (
            ("entry", (4, 5)),
            Facts {
                events: Set::from(["second"]),
                ..Facts::default()
            },
        ),
        (
            ("sample", (4, 5)),
            Facts {
                events: Set::from(["first"]),
                residual: vec!["OTHER:a"],
                ..Facts::default()
            },
        ),
        (
            ("sample", (7, 8)),
            Facts {
                events: Set::from(["first", "second"]),
                residual: vec!["OTHER:b"],
                ..Facts::default()
            },
        ),
    ]);
    let result = check_reference(
        report(&behavior, &defs, &events, &edges),
        "ceacdc2852a4b1d8bed9ce3f7abaa508ded1da72227e827a5730773378042548",
        "2ae2433a245dee1a00142d429a19eb15b3df90f89c070a1bb3c9881447c8ff45",
    );
    assert_eq!(result["event_scheduled_rules"], 2);
    assert_eq!(result["mixed_event_rules"], 1);
    assert_eq!(result["no_event_rules"], 1);
}
