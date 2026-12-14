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
        "complementary_d_register" => {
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
            let preset = r["independent_preset"] == true;
            'search: for publish in [false, true] {
                for _ in 0..cycle.len() {
                    let initial = seed;
                    seed = advance(seed);
                    if !preset && (initial != 0 || publish && reset != 0) {
                        continue;
                    }
                    for invert in [false, true] {
                        let tap = |s: usize| (s & 1) ^ usize::from(invert);
                        if !publish && tap(initial) as u64 != reset {
                            continue;
                        }
                        let mut s = initial;
                        let matches = cycle.iter().all(|&want| {
                            let old = s;
                            s = advance(s);
                            b'0' + tap(if publish { old } else { s }) as u8 == want
                        });
                        if matches && s == initial {
                            witness = Some((initial, publish, invert));
                            break 'search;
                        }
                    }
                }
            }
            let (initial, publish, invert) = witness?;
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
                 "tap_pin_role":if invert {"Q_n"}else{"Q"},"registered_output":publish,
                 "publication":if publish {"Connect stage 0's selected tap to the extra D input. Publish the extra flip-flop's Q."}else{"Publish the selected stage 0 tap directly."},
                 "reset_output":reset,"initialization":if preset {"Use PRE_n for stored ones and CLR_n for zeros. Keep the other asynchronous input inactive and release before the first edge."} else {"Clear all stages together. Release CLR_n before the first active edge; tie unused D inputs low."},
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

/// A counter and one decoded pair of taps can supply a registered phase
/// output. Compare one full counter period, including the wrap back to zero.
fn registered_taps(props: &Value, counter: &Value, db: &[Value]) -> Option<Value> {
    let resource = &counter["resource"];
    let cycle = props["cycle"].as_str()?.as_bytes();
    if resource["model"] != "binary_counter"
        || resource["edge"] != "rising"
        || props["active_edge"] != resource["edge"]
        || props["prefix"] != ""
        || !cycle.len().is_power_of_two()
        || cycle.len() < 4
    {
        return None;
    }
    let high = cycle.len().ilog2() - 1;
    if u64::from(high) >= resource["width"].as_u64()? {
        return None;
    }
    let xor = db.iter().filter(|p| allocation::supply(p)).find(|p| {
        p["logic_sites"]["fixed_truth"] == 6
            && p["logic_sites"]["sites"][0]["inputs"]
                .as_array()
                .is_some_and(|s| s.len() == 2)
    })?;
    let ff = allocation::sampling_ff(db)?;
    let reset = props["reset_output"].as_u64().filter(|&b| b <= 1)?;
    for low in 0..high {
        for invert in [false, true] {
            if cycle.iter().enumerate().all(|(old, &v)| {
                ((((old >> low) ^ (old >> high) ^ usize::from(invert)) & 1) as u8 + b'0') == v
            }) {
                return Some(
                    json!({"part":counter["part"],"packages":3,"classification":"ASSISTED_MATCH",
                   "devices":[counter["part"],xor["part"],ff["part"]],"required":props,
                   "implementation":{"counter":resource["settings"],"counter_reset":resource["reset"],
                    "tap_bits_lsb_zero":[low,high],"xor_inputs_and_output":xor["logic_sites"]["sites"][0],
                    "publication":"Clock the counter and D flip-flop together. Connect the two old counter taps to XOR and XOR to D.",
                    "output_pin":ff["resource"]["pins"][if invert {"Q_n"}else{"Q"}][0],
                    "ff_initial_q":reset^u64::from(invert),"ff_pins":ff["resource"]["pins"]},
                   "source":[counter["source"],xor["source"],ff["source"]],"conditions":EDGE_CONDITIONS,
                   "scope":"Counting from clear. The observable taps repeat every complete accepted edge period. All initialized levels were compared; check counter through XOR to D setup and hold."}),
                );
            }
        }
    }
    None
}

pub(super) fn compare(
    g: &FunctionGraph,
    db: &[Value],
    direct: &[Value],
    configurations: &[Value],
) -> Vec<Value> {
    let mut offers = Vec::new();
    for (id, f) in &g.features {
        for d in db.iter().filter(|d| allocation::supply(d)) {
            let r = &d["resource"];
            if f.evidence["period_retirements"].is_number() && r["model"] == "rc_timer" {
                offers.push(json!({"function":id,"part":d["part"],"packages":1,"source":d["source"],
                    "classification":"FUNCTIONAL_ALTERNATIVE","external_parts":r["external_parts"],
                    "conditions":"An astable RC timer can supply a repeating pulse if the application accepts its duty range, frequency tolerance and startup behavior. Determine the required high and low times in seconds before choosing R and C. Instruction counts alone do not specify these times or reproduce the initial high-impedance interval."}));
            }
            if r["model"] == "counter_with_capture"
                && f.kind == Kind::DataHold
                && let Some(source) = f.evidence["count_source"].as_str()
                && let Some(counter) = g.features.get(source)
                && counter.kind == Kind::Counter
                && counter.width == f.width
                && r["width"].as_u64().is_some_and(|w| f.width as u64 <= w)
                && g.connections
                    .iter()
                    .any(|e| e["from"] == source && e["to"] == *id && e["width"] == f.width)
            {
                let mismatched_edge =
                    r["count_edge"] != counter.edge || r["capture_edge"] != f.edge;
                let clear_missing = (f.evidence["during_count_reset"] == "clear"
                    || f.evidence["clear_gpio_active_high"].is_number())
                    && r["storage_clear"] == false;
                // A wired binding already includes both connected states and the
                // startup protocol. Keep rejected or otherwise unbound comparisons.
                if !mismatched_edge
                    && !clear_missing
                    && configurations.iter().any(|c| {
                        c["status"] == "CONDITIONAL MATCH"
                            && c["counter_state_word"].is_number()
                            && c["counter_state_word"] == counter.evidence["word"]
                            && c["capture_state_word"] == f.evidence["word"]
                            && d["part"]
                                .as_str()
                                .is_some_and(|part| c["devices"].get(part).is_some())
                    })
                {
                    continue;
                }
                offers.push(json!({"function":id,"part":d["part"],"packages":1,"source":d["source"],
                    "classification":if mismatched_edge || clear_missing {"INCOMPATIBLE"} else {"UNDETERMINED"},
                    "required_count_edge":counter.edge,"required_capture_edge":f.edge,
                    "compared":r,"count_or_capture_edge_differs":mismatched_edge,"missing_storage_clear":clear_missing,
                    "conditions":"Direct two-clock substitution. Clocking the output register is required to publish a cleared count. Check enable, startup, simultaneous events and sampling before claiming a match."}));
            }
            if f.evidence["family"] == "edge-sequence"
                && let Some(mut v) = registered_taps(&f.evidence["properties"], d, db)
            {
                v["function"] = json!(id);
                offers.push(v);
            }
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
    for group in groups {
        let p = &group["parameters"];
        let has = |action: &str| {
            p["actions"]
                .as_array()
                .is_some_and(|a| a.iter().any(|v| v == action))
        };
        let (model, width_field, implementation, conditions) = match group["kind"].as_str() {
            Some("up_down_counter") | Some("guarded_counter")
                if has("decrement") && (has("increment") || has("load")) =>
            {
                (
                    "dual_clock_up_down_counter",
                    "width",
                    "Cascade CO_n to UP and BO_n to DOWN in order of increasing significance. Use only the required low Q outputs. Drive the other count clock high during each accepted pulse.",
                    "The decoded guard and a hazard-free pulse generator are outside this binding. Qualify parallel load, asynchronous clear, cascade settling and registered pad publication separately.",
                )
            }
            Some("parallel_load_shift_register") => (
                "bidirectional_shift_register",
                "lanes",
                "Cascade the serial inputs and Q outputs in shift order. Clock the stages together; select parallel data for load, shift for an accepted step, and hold otherwise.",
                "Supply data, mode decoding, initialization, any partial-stage wiring, and previous-value publication separately. Check setup/hold on the common clock.",
            ),
            _ => continue,
        };
        let Some(width) = group["width_bits"].as_u64().filter(|w| *w > 0) else {
            continue;
        };
        for d in db
            .iter()
            .filter(|d| allocation::supply(d) && d["resource"]["model"] == model)
        {
            let r = &d["resource"];
            let Some(lanes) = r[width_field].as_u64().filter(|n| *n > 0) else {
                continue;
            };
            let count = width.div_ceil(lanes);
            if count <= allocation::MAX_DISCRETE_PACKAGES {
                offers.push(json!({"function":group["kind"],"root":group["root"],"part":d["part"],
                    "packages":count,"width":width,"state_word":p["state_word"],"equation":p["equation"],"bindings":p["bindings"],
                    "classification":"PARTIAL_IMPLEMENTATION","source":d["source"],"pins":r["pins"],"implementation":implementation,"conditions":conditions}));
            }
        }
    }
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
    offers.sort_by_key(|o| {
        (
            match o["classification"].as_str() {
                Some("FULL_FUNCTION_MATCH") => 0,
                Some("ASSISTED_MATCH") => 1,
                Some("FUNCTIONAL_ALTERNATIVE") => 2,
                Some("PARTIAL_IMPLEMENTATION") => 3,
                _ => 4,
            },
            o["packages"].as_u64(),
        )
    });
    offers
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn divider_checks_startup_phase_and_the_entire_cycle() {
        let ff = json!({"resource":{"model":"complementary_d_register","lanes":2,"independent_preset":true,"edge":"rising"}});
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
