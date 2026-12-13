//! Catalog-backed alternatives for the same sampled state. Each root gets at
//! most one implementation. Keep every remaining reachable word net visible.
use super::*;
use crate::word_updates::gpio::cuts::{Circuits, Replacement};

struct Offer {
    word: usize,
    root: usize,
    ports: Vec<usize>,
    parts: BTreeMap<String, usize>,
    row: Value,
}
fn parts(device: &Value, n: usize) -> BTreeMap<String, usize> {
    BTreeMap::from([(device["part"].as_str().unwrap().to_owned(), n)])
}
fn candidates(c: &Circuits, db: &[Value], clock: &Value) -> Vec<Offer> {
    let model = |name: &str| {
        db.iter()
            .find(|d| d["resource"]["model"] == name && allocation::supply(d))
    };
    let mut choices = vec![];
    if let (Some(bank), Some(mux)) = (model("positive_d_register"), model("common_select_mux")) {
        for reg in &c.storage {
            let [(select, high)] = reg.write_when[..] else {
                continue;
            };
            if reg.role != "internal" || reg.initial != 0 || reg.priority_clear.is_some() {
                continue;
            }
            let bits = (0..32)
                .filter(|i| reg.variable_mask >> i & 1 != 0)
                .collect::<Vec<_>>();
            if bits.is_empty() {
                continue;
            }
            let br = &bank["resource"];
            let mr = &mux["resource"];
            let nb = br["lanes"].as_u64().unwrap() as usize;
            let nm = mr["lanes"].as_u64().unwrap() as usize;
            let mut devices = parts(bank, bits.len().div_ceil(nb));
            devices.extend(parts(mux, bits.len().div_ceil(nm)));
            let mut lanes = vec![];
            for (i, bit) in bits.iter().enumerate() {
                let bp = &br["pins"];
                let mp = &mr["pins"];
                lanes.push(json!({"bit":bit,"bank_package":1+i/nb,"mux_package":1+i/nm,
                    "q_to_mux_feedback_pin": [bp["Q"][i%nb].clone(),mp[if high{"A"}else{"B"}][i%nm].clone()],
                    "new_data_to_mux_pin":mp[if high{"B"}else{"A"}][i%nm],"mux_out_to_d_pin":[mp["Y"][i%nm].clone(),bp["D"][i%nb].clone()]}));
            }
            let feedback_ps = (|| {
                br["timing"]["max_clk_q_ps"]
                    .as_u64()?
                    .checked_add(mr["max_data_y_ps"].as_u64()?)?
                    .checked_add(br["timing"]["min_setup_ps"].as_u64()?)
            })();
            choices.push(Offer{word:reg.word,root:reg.d,ports:vec![select,reg.write_data],parts:devices,row:json!({
                "method":"enabled_register","state_word":reg.word,"root":reg.d,"select_net":select,"write_data_net":reg.write_data,
                "sample":"Rising CLK. Drive mux select from the sampled guard, G low. Connect active-low clear to the initialization controller; release before enabling the sample clock.",
                "clock_pin":br["pins"]["CLK"],"clear_n_pin":br["pins"]["CLR_n"],"mux_select_pin":mr["pins"]["select"],"mux_enable_n_pin":mr["pins"]["enable_n"],"lanes":lanes,
                "feedback_path_ps_at_50pf":feedback_ps,"timing_scope":"Register Q through mux data to D setup, before board skew. Check incoming select and data paths separately.",
                "source":[bank["source"],mux["source"]]})});
        }
    }
    let mut timer_rows = BTreeMap::<(usize, String), Vec<Offer>>::new();
    for group in &c.groups {
        let p = &group["parameters"];
        let root = group["root"].as_u64().unwrap() as usize;
        let width = group["width_bits"].as_u64().unwrap() as usize;
        if p["cell"] == "event_saturating_up"
            && let Some(d) = model("synchronous_binary_counter")
            && let (Some(word), Some(limit), Some(event)) = (
                p["state_word"].as_u64(),
                p["max"].as_u64(),
                p["bindings"]["event"].as_u64(),
            )
            && let Some(st) = c
                .storage
                .iter()
                .find(|s| s.word == word as usize && s.d == root)
            && st.initial == 0
            && limit > 0
            && limit == u64::from(st.variable_mask)
            && limit & (limit + 1) == 0
        {
            let r = &d["resource"];
            let digit_bits = r["lanes"].as_u64().unwrap() as usize;
            let digits = width.div_ceil(digit_bits);
            let mut ports = vec![event as usize];
            let clear = st.priority_clear.map(|(net, high)| {
                ports.push(net);
                json!({"net":net,"active_high":high})
            });
            choices.push(Offer{word:st.word,root,ports,parts:parts(d,digits),row:json!({
                "method":"Cascaded enabled synchronous counter","root":root,"state_word":word,"width_bits":width,
                "packages":digits,"pins":r["pins"],"source":d["source"],"synchronous_clear":clear,"initial":0,
                "count_enable":{"sampled_event_net":event,"q_less_than":limit},
                "wiring":"Use the common rising sample clock. Assert CLR_n low at reset or the source priority-clear condition. LOAD_n high and D low. ENP on all digits receives event AND (old Q < limit). ENT on digit zero is high, then each RCO drives the next ENT. Take low Q bits in digit order. Boundary event, gating, reset generation and GPIO publication require separate implementation."})});
        }
        if group["kind"] == "serial_shift"
            && let Some(d) = model("shift_with_storage")
        {
            let r = &d["resource"];
            if width > r["width"].as_u64().unwrap() as usize || p["initial"] != 0 {
                continue;
            }
            let q: Vec<_> = (0..width)
                .map(|bit| {
                    r["pins"]["Q"][if p["direction"] == "right" {
                        width - 1 - bit
                    } else {
                        bit
                    }]
                    .clone()
                })
                .collect();
            let ports = group["boundary_nets"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(Value::as_u64)
                .map(|x| x as usize)
                .filter(|i| c.nets[i].op != "previous")
                .collect();
            choices.push(Offer{word:p["word"].as_u64().unwrap() as usize,root,ports,parts:parts(d,1),row:json!({
                "method":"serial shift and parallel publication","root":root,"state_word":p["word"],"shift":p["direction"],
                "serial_gpio":p["serial_gpio"],"serial_pin":r["pins"]["SER"],"parallel_pins_lsb_first":q,
                "write_when":p["write_when"],"pins":r["pins"],"clocking":"SRCLK rises once per accepted sample. RCLK transfers the previous shift word at each publication. Implement glitch-free sample qualification and establish SRCLK/RCLK setup or the tied-clock exception.",
                "initialization":"OE high; clear shift state using SRCLR low, pulse RCLK to copy zero, then release clear and enable outputs.",
                "timing":r,"source":d["source"]})});
        }
        if group["kind"] == "phase_compare" {
            for d in db
                .iter()
                .filter(|d| d["pwm_timer"].is_object() && allocation::supply(d))
            {
                let t = &d["pwm_timer"];
                let capacity = 1u64 << t["bits"].as_u64().unwrap();
                let period = p["period_samples"].as_u64().unwrap();
                let rate = timer::MODEL_CLOCK_HZ;
                let k = match (
                    clock["bio_clock_hz"].as_u64(),
                    clock["quantum_divider_raw"].as_u64(),
                ) {
                    (None, None) => 1,
                    (Some(f), Some(q))
                        if f > 0
                            && q & 65535 == 0
                            && rate.checked_mul(q >> 16).is_some_and(|x| x % f == 0) =>
                    {
                        rate * (q >> 16) / f
                    }
                    _ => continue,
                };
                if k == 0 || k > capacity / period {
                    continue;
                }
                let threshold = p["threshold_net"].as_u64().unwrap() as usize;
                timer_rows.entry((p["counter_word"].as_u64().unwrap() as usize,d["part"].to_string())).or_default().push(Offer{word:p["counter_word"].as_u64().unwrap() as usize,root,ports:vec![threshold],parts:parts(d,1),row:json!({
                    "method":"hardware phase and compare channel","root":root,"state_word":p["counter_word"],"counter_root":p["counter_root"],
                    "timer":t["name"],"pin":t["pins"][0],"mode":t["mode"],"clock_setup":t["clock_setup"],"timer_tick_hz":rate,
                    "settings":{t["period_register"].as_str().unwrap():k*period-1,"CNT_at_first_compare":k*((p["initial"].as_u64().unwrap()+1)%period)},
                    "available_compare_registers":t["compare_registers"],"available_pins":t["pins"],"compare_register":t["compare_registers"][0],"threshold_net":threshold,"ticks_per_setting":k,
                    "sample_rate_hz":{"numerator":rate,"denominator":k},"setting_range":[0,(period-1).min((capacity-1)/k)],
                    "interface":"Apply each sampled threshold before its comparison; keep external interlocks and preceding-sample publication in the residual logic. A buffered compare update only at wrap cannot service a changing per-sample threshold.",
                    "source":t["source"]})});
            }
        }
    }
    for channels in timer_rows.into_values() {
        if channels.len() > 1 {
            let first = &channels[0];
            let regs = first.row["available_compare_registers"].as_array().unwrap();
            let pins = first.row["available_pins"].as_array().unwrap();
            let used = channels.len().min(regs.len()).min(pins.len());
            if used > 1 {
                let mut row = first.row.clone();
                row["channels"]=json!(channels[..used].iter().enumerate().map(|(i,ch)|json!({
                    "root":ch.root,"threshold_net":ch.ports[0],"pin":pins[i],"compare_register":regs[i],
                    "ticks_per_setting":ch.row["ticks_per_setting"]
                })).collect::<Vec<_>>());
                choices.push(Offer {
                    root: first.root,
                    word: first.word,
                    ports: first.ports.clone(),
                    parts: first.parts.clone(),
                    row,
                });
            }
        }
        choices.extend(channels);
    }
    choices
}
pub(super) fn configurations(c: &Circuits, db: &[Value], clock: &Value) -> Vec<Value> {
    let offers = candidates(c, db, clock);
    if offers.is_empty() {
        return vec![];
    }
    let mut by_word = BTreeMap::<usize, Vec<usize>>::new();
    for (i, o) in offers.iter().enumerate() {
        by_word.entry(o.word).or_default().push(i)
    }
    let alternatives = by_word.into_values().collect::<Vec<_>>();
    let mut search = search::Search::new(256);
    let mut configs = vec![];
    let reserve = |choices: &Vec<usize>, prev: &Vec<usize>| {
        let mut next = Vec::new();
        for &i in choices {
            // Separate packages can always be reserved. This pass can reserve
            // only one instance of a modeled MCU timer on each board design.
            let o = &offers[i];
            if o.row["timer"].is_string()
                && prev.iter().any(|&j| offers[j].row["timer"].is_string())
            {
                continue;
            }
            let mut chosen = prev.clone();
            chosen.push(i);
            next.push(chosen)
        }
        next.push(prev.clone());
        next
    };
    let mut record = |indices: Vec<usize>| {
        if indices.is_empty() {
            return false;
        }
        let mut devices = BTreeMap::<String, usize>::new();
        let mut cuts = BTreeMap::new();
        let mut rows = vec![];
        for i in indices {
            let o = &offers[i];
            for (part, n) in &o.parts {
                *devices.entry(part.clone()).or_default() += n
            }
            cuts.insert(
                o.root,
                Replacement {
                    sources: o.ports.clone(),
                    expression: String::new(),
                },
            );
            if let Some(counter) = o.row["counter_root"].as_u64() {
                cuts.insert(
                    counter as usize,
                    Replacement {
                        sources: vec![],
                        expression: String::new(),
                    },
                );
            }
            for ch in o.row["channels"].as_array().into_iter().flatten() {
                cuts.insert(
                    ch["root"].as_u64().unwrap() as usize,
                    Replacement {
                        sources: vec![ch["threshold_net"].as_u64().unwrap() as usize],
                        expression: String::new(),
                    },
                );
            }
            rows.push(&o.row)
        }
        let live = c.needed(&cuts);
        let residual: Vec<_> = live
            .iter()
            .filter(|i| !cuts.contains_key(i) && c.nets[i].kind != "wire")
            .collect();
        configs.push(json!({"implementation":"Catalog subgraph cover","devices":devices,"assignments":rows,
            "status":"PARTIAL MATCH","qualification":"NOT_TESTED","residual_operation_nets":residual,
            "unassigned":["Implement residual net logic, clock/guard routes, initialization, inter-block transfers and snapped pad publication."],
            "conditions":"Each package binding implements its stated cut at the clock boundary. Chip subtotal covers only assigned packages. Input aperture, board timing and startup require qualification."}));
        false
    };
    search.visit(&alternatives, Vec::<usize>::new(), &reserve, &mut record);
    for row in &mut configs {
        row["cover_search"] =
            json!({"visited":search.visited,"truncated":search.truncated,"limit":256});
    }
    configs
}
