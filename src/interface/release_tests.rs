//! Port the physical GPIO output recipe, electrical truth table and project selection checks together.
use super::Kind;
use crate::{file_hash::sha256, project, xschem::read_json};
use regex::Regex;
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

#[test]
fn release_regression_gpio_output_support() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let tech = root.join("technology");
    let lib: Value = read_json(&tech.join("support_recipes_v1.json")).unwrap();
    let recipe = &lib["recipes"]["tr1um_gpio_o_v1"];
    assert_eq!(recipe["kind"], "gpio_output");
    let file = |kind: &str| {
        let path = tech.join(recipe[kind].as_str().unwrap());
        assert_eq!(sha256(&path).unwrap(), recipe["sha256"][kind]);
        fs::read_to_string(&path).unwrap()
    };
    let sch = file("sch");
    let sym = file("sym");
    let ports = BTreeSet::from(["VDD", "VSS", "PAD", "OUT", "OUT_B", "DIR", "DIR_B"]);
    assert_eq!(
        recipe["ports"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect::<BTreeSet<_>>(),
        ports
    );
    let pin = Regex::new(r"\{name=([^ }]+) dir=").unwrap();
    assert_eq!(
        pin.captures_iter(&sym)
            .map(|m| m.get(1).unwrap().as_str())
            .collect::<BTreeSet<_>>(),
        ports
    );
    for forbidden in ["BUF_X1", "BUF_X2", "INPUT_VALUE"] {
        assert!(!sch.contains(forbidden));
    }
    let shared = fs::read_to_string(tech.join("tr1um_hand_support_v1/gpio_io.sch")).unwrap();
    let geometry: Value = read_json(&tech.join("tr1um_xschem_symbol_geometry.json")).unwrap();
    for cell in ["NAND2", "AND2_X1"] {
        assert_eq!(
            sch.matches(&format!("TR-1um_5_stdcell/{cell}.sym")).count(),
            1
        );
        for (pin, y) in [("A", -20), ("B", 20)] {
            let p = &geometry["cells"][cell]["pins"][pin];
            assert_eq!(p["x"].as_f64(), Some(-20.0));
            assert_eq!(p["y"].as_f64(), Some(f64::from(y)));
        }
    }
    for token in [
        "C {TR-1um_5_stdcell/NAND2.sym} 70 60 0 0 {name=x1}",
        "C {TR-1um_5_stdcell/AND2_X1.sym} 70 200 0 0 {name=x2}",
        "C {TR-1umLIB/MP.sym} 200 60 0 0 {name=XM1",
        "C {TR-1umLIB/MN.sym} 200 200 0 0 {name=XM2",
        "N 0 40 50 40 {lab=DIR_B}",
        "N 50 80 50 100 {lab=OUT}",
        "N 40 180 50 180 {lab=DIR_B}",
        "N 20 220 50 220 {lab=OUT_B}",
    ] {
        assert!(sch.contains(token) && shared.contains(token), "{token}");
    }
    for oe in [false, true] {
        for out in [false, true] {
            let p_gate = !(oe && out);
            let n_gate = oe && !out;
            let (p_on, n_on) = (!p_gate, n_gate);
            assert!(!(p_on && n_on));
            assert_eq!(
                (p_on, n_on),
                match (oe, out) {
                    (false, _) => (false, false),
                    (true, true) => (true, false),
                    (true, false) => (false, true),
                }
            );
        }
    }
    for k in [Kind::PushPullOutput, Kind::BidirectionalGpioNoReadback] {
        assert_eq!(k.support("auto").unwrap(), "gpio_o");
    }
    for k in [Kind::BidirectionalGpio, Kind::PushPullOutputReadback] {
        assert_eq!(k.support("auto").unwrap(), "gpio_io");
        assert!(k.support("gpio_o").is_err());
    }
    let single = [("TICK", "direct"), ("OUT", "gpio_o")];
    let i2c = [
        ("SCL", "direct"),
        ("SDA", "sda_io"),
        ("GPIO0", "gpio_io"),
        ("GPIO1", "gpio_io"),
    ];
    for (name, want) in [
        ("clock_divider_by4", single.as_slice()),
        ("clock_divider_by4_75pct", &single),
        ("serial_pattern_1101", &single),
        ("set_after_3_rises", &single),
        ("i2c_gpio_2bit", &i2c),
    ] {
        let (_, cfg) =
            project::load(&root.join("examples").join(name).join("bio2rtl.toml")).unwrap();
        let got = cfg
            .io
            .iter()
            .map(|io| (io.name.as_str(), io.support.as_str()))
            .collect::<BTreeMap<_, _>>();
        assert_eq!(got, want.iter().copied().collect(), "{name}");
    }
    println!("GPIO_O_SUPPORT_REGRESSION: PASS");
}
