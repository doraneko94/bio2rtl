//! Quantify only the updated word. A proposed event is materialized on existing
//! operand ports, then requalified at the original guard for every consumer.
use super::*;
use crate::word_updates::gpio::{
    cuts::{Circuits, Net},
    functions::{Sample, sample_variable},
};

pub(super) fn regenerate(
    s: &mut Sample,
    c: &mut Circuits,
    triggers: &[super::recognition::Trigger<'static>],
) -> Vec<Value> {
    let mut offers = Vec::new();
    let words: Vec<_> = c
        .storage
        .iter()
        .filter(|r| r.role == "internal")
        .map(|r| (r.word, r.d, r.initial))
        .collect();
    for (word, d, initial) in words {
        let cone = super::groups::cone(c, d, &[]);
        for &avail in &cone {
            let condition = &c.nets[&avail];
            if condition.variable_mask != 1 || condition.fixed_ones != 0 {
                continue;
            }
            let a = s.net_bits[avail][0];
            let in_word = |v| sample_variable(v).0 == word;
            let support = s.bdd.support(a);
            if support.is_empty() || !support.iter().copied().all(in_word) {
                continue;
            }
            for &guard in cone.range(avail + 1..) {
                let n = &c.nets[&guard];
                if n.variable_mask != 1 || n.fixed_ones != 0 || !matches!(n.op, "both" | "and") {
                    continue;
                }
                let g = s.net_bits[guard][0];
                if g < 2 || g == a || s.bdd.and(a, g) != g {
                    continue;
                }
                let e = s.bdd.exists(g, &in_word);
                if e < 2 || s.bdd.and(a, e) != g || s.bdd.support(e).iter().copied().any(in_word) {
                    continue;
                }
                let Some(event) = realize(s, c, guard, e, word) else {
                    continue;
                };
                let edge = triggers.iter().find(|t| t.0 == e && t.1.is_some());
                if let Some((_, Some((pin, _)), name)) = edge {
                    c.sample_edges.insert(event, (*pin, name));
                }
                let p = json!({"cell":"qualified_event","bindings":{"available":avail,"event":event},"equation":["both","available","event"],
                    "state_word":null,"factored_word":word,"proof":"Existential abstraction over old state; reconstructed guard equals original for all states in the certified domain","sample_edge":c.sample_edges.get(&event)});
                offers.push(super::groups::group(
                    c,
                    guard,
                    "qualified_event",
                    &[avail, event],
                    1,
                    p,
                ));
                // Recognize the complete increment, including outer synchronous clear.
                let r = c.storage.iter().find(|r| r.word == word).unwrap();
                let add = &c.nets[&r.write_data];
                let limit = &c.nets[&avail];
                if add.op != "add"
                    || limit.op != "ltu"
                    || !add.inputs.contains(&guard)
                    || !r.write_when.is_empty()
                {
                    continue;
                }
                let q = limit.inputs[0];
                let Some(max) = c.nets[&limit.inputs[1]]
                    .value
                    .filter(|_| c.nets[&limit.inputs[1]].op == "literal")
                else {
                    continue;
                };
                if c.nets[&q].op != "previous"
                    || c.nets[&q].value != Some(word as u32)
                    || !add.inputs.contains(&q)
                    || initial > max
                {
                    continue;
                }
                let mut pins = BTreeMap::from([("q".to_owned(), q), ("event".into(), event)]);
                let mut equation = json!([
                    "select",
                    ["both", ["ltu", "q", max], "event"],
                    ["add", "q", 1],
                    "q"
                ]);
                if let Some((reset, high)) = r.priority_clear {
                    pins.insert("clear".into(), reset);
                    equation = if high {
                        json!(["select", "clear", 0, equation])
                    } else {
                        json!(["select", "clear", equation, 0])
                    };
                }
                if super::functional::equivalent(s, c, d, &pins, &equation) {
                    let ports = pins.values().copied().collect::<Vec<_>>();
                    offers.push(super::groups::group(c,d,"saturating_counter",&ports,32-max.leading_zeros(),
                        json!({"cell":"event_saturating_up","state_word":word,"min":0,"max":max,"initial":initial,"bindings":pins,"equation":equation,"sample_edge":c.sample_edges.get(&event),"proof":"Endpoint-gated unit increment, zero clear and initial in range; exact retained next word checked by ROBDD."})));
                }
            }
        }
    }
    offers
}

fn realize(s: &mut Sample, c: &mut Circuits, root: usize, e: usize, word: usize) -> Option<usize> {
    let mut frontier = BTreeSet::new();
    let mut seen = BTreeSet::new();
    let mut stack = c.nets[&root].inputs.clone();
    while let Some(k) = stack.pop() {
        if !seen.insert(k) {
            continue;
        }
        let n = &c.nets[&k];
        if n.variable_mask == 1
            && n.fixed_ones == 0
            && !s
                .bdd
                .support(s.net_bits[k][0])
                .iter()
                .any(|&v| sample_variable(v).0 == word)
        {
            frontier.insert(k);
        }
        stack.extend(&n.inputs);
    }
    if let Some(k) = frontier.iter().find(|&&k| s.net_bits[k][0] == e) {
        return Some(*k);
    }
    let pins: Vec<_> = frontier.into_iter().take(32).collect();
    let support = s.bdd.support(e);
    if support.len() > 8 {
        return None;
    }
    let mut divisors = Vec::new();
    for &id in &pins {
        let f = s.net_bits[id][0];
        if s.bdd.support(f).is_subset(&support) {
            divisors.push((f, Recipe::Pin(id)));
        }
    }
    let positive = divisors.clone();
    for (f, p) in &positive {
        let inverse = s.bdd.not(*f);
        if !divisors.iter().any(|(k, _)| *k == inverse) {
            divisors.push((
                inverse,
                Recipe::gate("xor", vec![p.clone(), Recipe::Const(1)]),
            ));
        }
    }
    let mut recipe = divisors.iter().find(|(f, _)| *f == e).map(|x| x.1.clone());
    'pairs: for op in ["and", "or", "xor"] {
        if recipe.is_some() {
            break;
        }
        for (i, (a, pa)) in divisors.iter().enumerate() {
            for (b, pb) in &divisors[i + 1..] {
                let f = match op {
                    "and" => s.bdd.and(*a, *b),
                    "or" => s.bdd.or(*a, *b),
                    _ => s.bdd.xor(*a, *b),
                };
                if f == e {
                    recipe = Some(Recipe::gate(op, vec![pa.clone(), pb.clone()]));
                    break 'pairs;
                }
            }
        }
    }
    if recipe.is_none() {
        let small = &divisors[..divisors.len().min(8)];
        'muxes: for (sel, ps) in small {
            for (lo, pl) in small {
                for (hi, ph) in small {
                    if lo != hi && s.bdd.mux(*sel, *hi, *lo) == e {
                        recipe = Some(Recipe::gate(
                            "select",
                            vec![ps.clone(), ph.clone(), pl.clone()],
                        ));
                        break 'muxes;
                    }
                }
            }
        }
    }
    let recipe = recipe.or_else(|| small_cut(&s.bdd, &support, e, &divisors));
    let recipe = recipe.or_else(|| {
        // Find actual detector input bits in the word DAG. A wide GPIO/state
        // leaf gets an explicit unsigned shift and one-bit mask.
        let mut vars = BTreeMap::new();
        for v in support {
            let (w, b, input) = sample_variable(v);
            let f = if input { s.input[b] } else { s.current[w][b] };
            let expr = if let Some((_, p)) = divisors.iter().find(|(k, _)| *k == f) {
                p.clone()
            } else {
                let (&id, _) = c.nets.iter().find(|(_, n)| {
                    (if input {
                        n.op == "sample"
                    } else {
                        n.op == "previous" && n.value == Some(w as u32)
                    }) && n.variable_mask >> b & 1 != 0
                })?;
                let leaf = if b == 0 {
                    Recipe::Pin(id)
                } else {
                    Recipe::gate("shr", vec![Recipe::Pin(id), Recipe::Const(b as u32)])
                };
                Recipe::gate("and", vec![leaf, Recipe::Const(1)])
            };
            vars.insert(v, expr);
        }
        let mut budget = 48;
        shannon(&s.bdd, e, &divisors, &vars, &mut budget)
    })?;
    let start = s.net_bits.len();
    let id = emit(s, c, &recipe);
    if s.net_bits[id][0] != e || s.net_bits[id][1..].iter().any(|&b| b != 0) {
        c.nets.retain(|&id, _| id < start);
        s.net_bits.truncate(start);
        return None;
    }
    Some(id)
}

#[derive(Clone)]
enum Recipe {
    Pin(usize),
    Const(u32),
    Gate(&'static str, Vec<Recipe>),
}
impl Recipe {
    fn gate(op: &'static str, args: Vec<Self>) -> Self {
        Self::Gate(op, args)
    }
}

/// Resubstitute a two-level cut on up to four independent Boolean variables.
/// Each row is one assignment in the same LSB-first order as library LUTs.
fn small_cut(
    bdd: &crate::structural_sv::bdd::Bdd,
    support: &BTreeSet<usize>,
    target: usize,
    divisors: &[(usize, Recipe)],
) -> Option<Recipe> {
    if support.len() > 4 {
        return None;
    }
    let positions: BTreeMap<_, _> = support.iter().copied().zip(0..).collect();
    let table = |root| {
        let mut truth = 0u16;
        for row in 0..1usize << support.len() {
            let mut f = root;
            while let Some((v, lo, hi)) = bdd.decision(f) {
                f = if row >> positions[&v] & 1 == 0 {
                    lo
                } else {
                    hi
                };
            }
            truth |= (f as u16) << row;
        }
        truth
    };
    let goal = table(target);
    let pins: Vec<_> = divisors
        .iter()
        .take(12)
        .map(|(f, p)| (table(*f), p))
        .collect();
    let combine = |a, b| [("and", a & b), ("or", a | b), ("xor", a ^ b)];
    let mut seen = BTreeSet::new();
    for (i, &(a, pa)) in pins.iter().enumerate() {
        for &(b, pb) in &pins[i + 1..] {
            for (op, middle) in combine(a, b) {
                if !seen.insert(middle) {
                    continue;
                }
                for &(c, pc) in &pins {
                    for (outer, result) in combine(middle, c) {
                        if goal == result {
                            return Some(Recipe::gate(
                                outer,
                                vec![Recipe::gate(op, vec![pa.clone(), pb.clone()]), pc.clone()],
                            ));
                        }
                    }
                }
            }
        }
    }
    None
}

fn shannon(
    bdd: &crate::structural_sv::bdd::Bdd,
    f: usize,
    divisors: &[(usize, Recipe)],
    vars: &BTreeMap<usize, Recipe>,
    budget: &mut usize,
) -> Option<Recipe> {
    if f < 2 {
        return Some(Recipe::Const(f as u32));
    }
    if let Some((_, p)) = divisors.iter().find(|(k, _)| *k == f) {
        return Some(p.clone());
    }
    *budget = budget.checked_sub(1)?;
    let (v, lo, hi) = bdd.decision(f)?;
    let x = vars.get(&v)?.clone();
    let l = shannon(bdd, lo, divisors, vars, budget)?;
    let h = shannon(bdd, hi, divisors, vars, budget)?;
    Some(match (lo, hi) {
        (0, 1) => x,
        (0, _) => Recipe::gate("and", vec![x, h]),
        (_, 1) => Recipe::gate("or", vec![x, l]),
        _ => Recipe::gate("select", vec![x, h, l]),
    })
}

fn emit(s: &mut Sample, c: &mut Circuits, r: &Recipe) -> usize {
    let (op, args, value, bits) = match r {
        Recipe::Pin(id) => return *id,
        Recipe::Const(v) => (
            "literal",
            vec![],
            Some(*v),
            crate::word_updates::gpio::functions::bits(*v),
        ),
        Recipe::Gate(op, children) => {
            let args: Vec<_> = children.iter().map(|child| emit(s, c, child)).collect();
            let a = s.net_bits[args[0]];
            let b = s.net_bits[args[1]];
            let bits = if *op == "select" {
                let z = s.net_bits[args[2]];
                std::array::from_fn(|i| s.bdd.mux(a[0], b[i], z[i]))
            } else {
                crate::word_updates::gpio::functions::binary(&mut s.bdd, op, a, b, u32::MAX)
                    .expect("supported event operation")
            };
            (*op, args, None, bits)
        }
    };
    let variable_mask = (0..32).fold(0, |m, b| m | (u32::from(bits[b] > 1) << b));
    let fixed_ones = (0..32).fold(0, |m, b| m | (u32::from(bits[b] == 1) << b));
    if let Some((&k, _)) = c.nets.iter().find(|(_, n)| {
        n.op == op
            && n.inputs == args
            && n.value == value
            && n.variable_mask == variable_mask
            && n.fixed_ones == fixed_ones
    }) {
        return k;
    }
    let operand_widths = args
        .iter()
        .map(|k| 32 - (c.nets[k].variable_mask | c.nets[k].fixed_ones).leading_zeros())
        .collect();
    let id = s.net_bits.len();
    s.net_bits.push(bits);
    c.nets.insert(
        id,
        Net {
            op,
            inputs: args,
            value,
            variable_mask,
            fixed_ones,
            operand_widths,
            kind: match op {
                "select" => "multiplexer",
                "shr" => "shift",
                "literal" => "wire",
                _ => "logic",
            },
        },
    );
    id
}
