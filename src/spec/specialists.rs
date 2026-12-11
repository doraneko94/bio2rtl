//! Small, catalog-backed substitutions for proved edge sequences and shift cuts.
use super::*;

const EDGE_CONDITIONS: &str = "Reset with the input low. Each accepted BIO edge must correspond to exactly one clean physical edge. Check minimum high/low times, missed short pulses, clock skew, setup, hold, reset recovery and publication latency at the actual supply and load.";

fn divider(props: &Value, dev: &Value) -> Option<Value> {
    let r = &dev["resource"];
    let cycle = props["cycle"].as_str()?.as_bytes();
    if props["prefix"] != ""
        || cycle.len() < 2
        || !cycle.len().is_multiple_of(2)
        || props["active_edge"] != r["edge"]
        || !cycle.iter().all(|b| matches!(b, b'0' | b'1'))
    {
        return None;
    }
    let reset = props["reset_output"].as_u64().filter(|v| *v <= 1)?;
    let (class, packages, wiring) = match r["model"].as_str()? {
        "binary_counter" => {
            if !cycle.len().is_power_of_two() {
                return None;
            }
            let tap = cycle.len().ilog2() - 1;
            if u64::from(tap) >= r["width"].as_u64()? {
                return None;
            }
            let signal = |n: usize| (((n >> tap) & 1) as u8) + b'0';
            let rotation = (0..cycle.len()).find(|phase| {
                cycle
                    .iter()
                    .enumerate()
                    .all(|(i, &level)| signal(i + 1 + phase) == level)
            })?;
            let direct = rotation == 0 && reset == 0;
            (
                if direct {
                    "FULL_FUNCTION_MATCH"
                } else {
                    "FUNCTIONAL_ALTERNATIVE"
                },
                1,
                json!({"tap_lsb_zero":tap,"settings":r["settings"],"reset":r["reset"],
              "phase_difference_edges":rotation,"part_reset_output":0,"required_reset_output":reset,
              "required_change":if direct {None} else {Some("Change the receiver's phase/startup contract. Clearing this counter establishes count zero.")}}),
            )
        }
        "dual_preset_dff" => {
            // Johnson ring with common clock. A publication FF samples the old tap when
            // the required startup level differs from the corresponding ring phase.
            let n = cycle.len() / 2;
            let lanes = r["lanes"].as_u64()? as usize;
            if lanes == 0 || n > 16 {
                return None;
            }
            let mask = (1usize << n) - 1;
            let advance = |s: usize| ((s << 1) | (1 ^ (s >> (n - 1)))) & mask;
            let mut seed = 0;
            let mut witness = None;
            for publish in [false, true] {
                for _ in 0..cycle.len() {
                    let initial = seed;
                    let mut s = initial;
                    seed = advance(seed);
                    if !publish && (s & 1) as u64 != reset {
                        continue;
                    }
                    let matches = cycle.iter().all(|&want| {
                        let old = s;
                        s = advance(s);
                        b'0' + ((if publish { old } else { s }) & 1) as u8 == want
                    });
                    if matches && s == initial {
                        witness = Some((initial, publish));
                        break;
                    }
                }
                if witness.is_some() {
                    break;
                }
            }
            let (initial, publish) = witness?;
            let count = (n + usize::from(publish)).div_ceil(lanes);
            if count > allocation::MAX_DISCRETE_PACKAGES as usize {
                return None;
            }
            (
                if count == 1 {
                    "FULL_FUNCTION_MATCH"
                } else {
                    "ASSISTED_MATCH"
                },
                count,
                json!({"stages":n,"initial_ring_bits_lsb_first":(0..n).map(|i|(initial>>i)&1).collect::<Vec<_>>(),
                 "clock":"All CLK pins receive the same input rising edge.","ring":"D[0] = /Q[last]; D[i] = Q[i-1].",
                 "publication":if publish {"Additional D = old Q[0]; use this flip-flop's Q."}else{"Use Q[0] directly."},
                 "reset_output":reset,"initialization":"Use PRE_n for stored ones and CLR_n for zeros. Keep the other asynchronous input inactive and release reset before the first edge.",
                 "package_pin_roles":r["pins"]}),
            )
        }
        _ => return None,
    };
    Some(
        json!({"part":dev["part"],"packages":packages,"classification":class,"source":dev["source"],
        "implementation":wiring,"required":props,"conditions":EDGE_CONDITIONS,"scope":"Initialized digital edge sequence and reset output. Physical timing remains open."}),
    )
}

pub(super) fn compare(g: &FunctionGraph, db: &[Value], direct: &[Value]) -> Vec<Value> {
    let mut offers = Vec::new();
    for (id, f) in &g.features {
        for d in db.iter().filter(|d| allocation::supply(d)) {
            if f.evidence["family"] == "edge-sequence"
                && let Some(mut v) = divider(&f.evidence["properties"], d)
            {
                v["function"] = json!(id);
                offers.push(v);
            }
        }
    }
    let groups = g
        .circuits
        .as_ref()
        .map(|c| c.groups.as_slice())
        .or_else(|| {
            g.evidence["retired_read_circuits"]["groups"]
                .as_array()
                .map(Vec::as_slice)
        })
        .unwrap_or(&[]);
    for group in groups.iter().filter(|g| g["kind"] == "serial_shift") {
        let p = &group["parameters"];
        let Some(width) = group["width_bits"]
            .as_u64()
            .filter(|w| (1..=32).contains(w))
        else {
            continue;
        };
        if !matches!(p["direction"].as_str(), Some("left" | "right"))
            || p["initial"] != 0
            || !p["serial_gpio"].is_number()
            || !p["write_when"].is_array()
        {
            continue;
        }
        for d in db.iter().filter(|d| {
            allocation::supply(d) && d["resource"]["model"] == "bidirectional_shift_register"
        }) {
            let r = &d["resource"];
            let Some(lanes) = r["lanes"].as_u64().filter(|&n| n > 0) else {
                continue;
            };
            let count = width.div_ceil(lanes);
            if count > allocation::MAX_DISCRETE_PACKAGES {
                continue;
            }
            let bits=(0..width).map(|i|{
                let stage=if p["direction"]=="left" {i} else {width-1-i};
                json!({"bit":i,"package":stage/lanes+1,"pin":r["pins"]["Q"][(stage%lanes) as usize]})
            }).collect::<Vec<_>>();
            offers.push(json!({"function":group["kind"],"root":group["root"],"part":d["part"],"packages":count,"classification":"PARTIAL_IMPLEMENTATION",
              "width":width,"outputs":bits,"source":d["source"],"serial_gpio":p["serial_gpio"],"guards":p["write_when"],
              "implementation":"Use the common sample clock, MR_n for reset to zero, DSR into Q0 and each preceding Q3 into the next DSR. Set S1:S0 to 01 for accepted writes and 00 for hold. Expose only the listed Q bits.",
              "conditions":"Supply the sample clock, guard, data and output publication separately. Compare reset recovery, setup and hold at 3.3 V. This covers the shift transfer at the analyzed boundary."}));
        }
    }
    for check in direct {
        let d = db.iter().find(|p| p["part"] == check["part"]).unwrap();
        let f = &g.features[check["function"].as_str().unwrap()];
        let e = &f.evidence;
        let alternate = allocation::supply(d)
            && e["family"] == "i2c-target"
            && [
                "address_7bit",
                "direction_register",
                "input_register",
                "output_register",
            ]
            .iter()
            .all(|k| e["properties"][k].is_number() && d["properties"][k].is_array())
            && e["external_input_trials"].as_array().is_some_and(|a| {
                !a.is_empty()
                    && d["direction_controlled_gpio"]
                        .as_u64()
                        .is_some_and(|n| a.len() <= n as usize)
            })
            && e["register_probes"].is_array();
        let class = if alternate && check["status"] == "NO MATCH" {
            "FUNCTIONAL_ALTERNATIVE"
        } else if check["status"] == "NO MATCH" {
            "INCOMPATIBLE"
        } else {
            "UNDETERMINED"
        };
        if !offers
            .iter()
            .any(|v| v["function"] == check["function"] && v["part"] == check["part"])
        {
            offers.push(json!({"function":check["function"],"part":d["part"],"packages":1,
                "classification":class,"source":d["source"],"compared":check["compared"],
                "required_change":d["adaptation"],"conditions":if alternate {
                    "Modify the host driver, initialize data before enabling outputs, mask unused bits and replace any BIO-specific ID read. Outputs power up as inputs. Verify startup pin levels, ACKs and repeated START with the application."
                }else{"Unmatched or untested interface conditions remain open."}}));
        }
    }
    offers
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn divider_checks_startup_phase_and_the_entire_cycle() {
        let ff = json!({"resource":{"model":"dual_preset_dff","lanes":2,"edge":"rising"}});
        let mut p = json!({"active_edge":"rising","reset_output":0,"cycle":"1001","prefix":""});
        let w = divider(&p, &ff).unwrap();
        assert_eq!(w["classification"], "ASSISTED_MATCH");
        assert_eq!(w["packages"], 2);
        p["reset_output"] = json!(1);
        assert_eq!(divider(&p, &ff).unwrap()["packages"], 1);
        p["active_edge"] = json!("falling");
        assert!(divider(&p, &ff).is_none());
        p["active_edge"] = json!("rising");
        p["cycle"] = json!("1011");
        assert!(divider(&p, &ff).is_none());
    }
}
