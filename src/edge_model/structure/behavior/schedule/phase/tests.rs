use super::*;
use crate::semantic_ssa::check_reference;

fn event(id: &str, bit: u8, edge: &'static str, qualifiers: &[&str]) -> CanonicalEvent {
    CanonicalEvent {
        event_id: id.into(),
        region: String::new(),
        latch: String::new(),
        gpio_bit: bit.into(),
        edge,
        qualifiers: qualifiers.iter().map(|&q| q.into()).collect(),
        source_candidates: Vec::new(),
        detector_blocks: Set::new(),
        success_targets: Set::new(),
    }
}

#[test]
fn phase_substitution_excludes_observed_registers_and_checks_every_possible_intervening_edge() {
    let width = Number::from(3);
    let domains = Domains {
        rows: ["external", "internal"]
            .map(|register| Domain {
                register,
                width: &width,
                uses: Map::from([("down", 1), ("up", 2)]),
                active: Set::from(["down", "up"]),
            })
            .into(),
        reset: Set::new(),
    };
    let observed = Map::from([("down", Set::from(["external"]))]);
    let mut events = vec![
        event("down", 7, "FALL", &[]),
        event("up", 7, "RISE", &[]),
        event("other", 9, "RISE", &["GPIO@BB013[7]=1"]),
        event("same", 7, "FALL", &["GPIO@BB001[0]=0"]),
    ];
    let phases = Phases::new(&events, &domains, &observed);
    let result = check_reference(
        phases.report(),
        "65dff0d8ba78a57b11df80b6e83d03cd92d17d6885961f59499cb424f42ec002",
        "b1f427cd8c96001197d7f696725b5e7f0f8cd74b7d4b01bab6e6384626672d8e",
    );
    assert_eq!(result["candidates"][0]["register"], "internal");
    let proof = check_reference(
        phases.proof(&events, domains.multi_bits()),
        "509dfc5ee463605a94a222f018871ebb7f0d459d70cae092893766764996165a",
        "96e21495f6dbb726c11a6b8d182bb65aa99f48516760ad87487c08f17ab1f2d3",
    );
    assert_eq!(proof["proven_bits"], 3);
    events.extend([
        event("alt", 7, "RISE", &["GPIO@BB004[4]=0"]),
        event("free", 9, "FALL", &["GPIO@BB001[7]=0", "GPIO@BB004[7]=1"]),
    ]);
    let phases = Phases::new(&events, &domains, &observed);
    let proof = check_reference(
        phases.proof(&events, domains.multi_bits()),
        "d51eea27df828054b9a7aeb9859fd0bf7de99df1c6351b65c927a7b4771ea15f",
        "86b67e19b237601f9adb56817615f40992eca0c2ff712aad3b9be6cdb461fe41",
    );
    assert_eq!(
        proof["rows"][0]["intervening_event_ids"],
        json!(["alt", "free"])
    );
    assert_eq!(proof["proven_bits"], 0);
}
