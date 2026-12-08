//! Recover a shift history, its complete-match consumers and its progress register from the IR.
use super::*;
use crate::semantic_json::refs;
use serde::Serialize;

#[derive(Serialize)]
pub(super) struct Candidate {
    pub register: String,
    pub width: u32,
    pub input_gpio_bit: i64,
    pub match_constants: Vec<i64>,
    pub observed_bits: Set<i64>,
    pub low_keep_width: u32,
    pub projected_bits: u32,
    pub saved_bits: u32,
    pub progress_register: Option<String>,
}

fn reg(e: &Value, r: &str) -> bool {
    e[0] == "REG" && e[1] == r
}
fn shift_terms(e: &Value, r: &str, shift: &mut bool, gpio: &mut Option<i64>) -> bool {
    if e[0] == "OP" && e[1] == "OR" {
        return items(&e[2]).iter().all(|x| shift_terms(x, r, shift, gpio));
    }
    if e[0] == "OP"
        && e[1] == "SHL"
        && matches!(items(&e[2]), [a,b] if reg(a,r) && constant(b)==Some(1))
    {
        *shift = true;
        return true;
    }
    if e[0] == "BIT_VALUE" && matches!(items(&e[1]), [tag] if tag == "GPIO_INPUT") {
        *gpio = int(&e[2]).ok();
        return gpio.is_some();
    }
    constant(e) == Some(0)
}
#[derive(Copy, Clone, Eq, PartialEq)]
pub(super) enum Update {
    Hold,
    Clear,
    Shift(i64),
    Other,
}
impl Update {
    pub fn read(expr: &Value, r: &str) -> Self {
        if reg(expr, r) {
            return Self::Hold;
        }
        if constant(expr) == Some(0) {
            return Self::Clear;
        }
        let mut saw_shift = false;
        let mut pin = None;
        if shift_terms(expr, r, &mut saw_shift, &mut pin)
            && saw_shift
            && let Some(pin) = pin
        {
            return Self::Shift(pin);
        }
        Self::Other
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Hold => "HOLD",
            Self::Clear => "CLEAR",
            Self::Shift(_) => "SHIFT",
            Self::Other => "OTHER",
        }
    }
}
pub(super) fn masked_equality(e: &Value, r: &str) -> Option<(i64, i64)> {
    if e[0] != "EQ" {
        return None;
    }
    for (lhs, rhs) in [(&e[1], &e[2]), (&e[2], &e[1])] {
        let Some(value) = constant(rhs) else { continue };
        if reg(lhs, r) {
            return Some((-1, value));
        }
        if lhs[0] == "OP"
            && lhs[1] == "AND"
            && let [a, b] = items(&lhs[2])
        {
            for (reg_operand, mask) in [(a, b), (b, a)] {
                if reg(reg_operand, r)
                    && let Some(mask) = constant(mask)
                {
                    return Some((mask, value));
                }
            }
        }
    }
    None
}

// Classify every use in one traversal and count each bit once per consumer expression.
fn bit_uses(e: &Value, r: &str, width: i64, bits: &mut Set<i64>) -> Result<bool> {
    if reg(e, r) {
        return Ok(false);
    }
    if e[0] == "BIT_VALUE" && reg(&e[1], r) {
        let b = int(&e[2])?;
        bits.insert(b);
        return Ok((0..width).contains(&b));
    }
    let mut valid = true;
    if let Some(xs) = e.as_array() {
        for x in xs {
            valid &= bit_uses(x, r, width, bits)?;
        }
    } else if let Some(map) = e.as_object() {
        for x in map.values() {
            valid &= bit_uses(x, r, width, bits)?;
        }
    }
    Ok(valid)
}

pub(super) struct Observed {
    pub candidate: Candidate,
    pub bit_consumers: usize,
}
pub(super) fn discover(table: &Value, ir: &Value) -> Result<Vec<Observed>> {
    let widths = items(&ir["storage_optimization"]["register_storage"])
        .iter()
        .map(|r| {
            Ok((
                name(&r["register"])?,
                r["semantic_width"].as_i64().unwrap_or(0),
            ))
        })
        .collect::<Result<Map<_, _>>>()?;
    let mut outcomes: Map<&str, Vec<(&Value, Update)>> = Map::new();
    let mut entries = Vec::new();
    for events in table["rows"]
        .as_object()
        .ok_or("missing direct rows")?
        .values()
    {
        for rows in events.as_object().ok_or("invalid direct events")?.values() {
            for row in array(rows)? {
                entries.push(row);
                if let Some(xs) = row["preserved_outcomes"].as_object() {
                    for (r, expr) in xs {
                        outcomes
                            .entry(r)
                            .or_default()
                            .push((row, Update::read(expr, r)));
                    }
                }
            }
        }
    }
    let mut result = Vec::new();
    'register: for (r, updates) in outcomes {
        let mut shifts = Vec::new();
        let mut pins = Set::new();
        for (row, update) in updates {
            match update {
                Update::Shift(pin) => {
                    pins.insert(pin);
                    shifts.push(row);
                }
                Update::Other => continue 'register,
                _ => {}
            }
        }
        if pins.len() != 1 {
            continue;
        }
        let sw = (*widths.get(r).unwrap_or(&32)).max(1);
        let mut eqs = Set::new();
        let mut bits = Set::new();
        let mut bit_consumers = 0;
        for row in &entries {
            let guards = items(&row["guard"]).iter().map(|g| &g["expression"]);
            let writes = row["preserved_outcomes"]
                .as_object()
                .into_iter()
                .flatten()
                .filter(|(k, _)| *k != r)
                .map(|(_, v)| v);
            for expr in guards.chain(writes) {
                let mut used = Set::new();
                let valid = bit_uses(expr, r, sw, &mut used)?;
                if let Some(eq) = masked_equality(expr, r) {
                    eqs.insert(eq);
                } else if !valid {
                    continue 'register;
                }
                bit_consumers += used.len();
                bits.extend(used);
            }
        }
        let masks = eqs
            .iter()
            .map(|(m, _)| *m)
            .filter(|m| *m >= 0)
            .collect::<Set<_>>();
        let Some(&mask) = masks.first() else { continue };
        let width = mask.trailing_ones();
        if masks.len() != 1
            || width == 0
            || mask as u64 != (1u64 << width) - 1
            || eqs.iter().any(|(_, c)| c & !mask != 0)
            || bits.iter().any(|b| *b >= i64::from(width))
        {
            continue;
        }
        let match_constants: Vec<_> = eqs
            .iter()
            .map(|(_, c)| c & mask)
            .collect::<Set<_>>()
            .into_iter()
            .collect();
        let low_keep_width = bits.last().map_or(0, |b| (b + 1) as u32);
        let projected_bits = match_constants.len() as u32 + low_keep_width;
        if projected_bits >= width {
            continue;
        }
        // A register present on every shift is necessarily present on the first one.
        let mut progress = Vec::new();
        for p in shifts[0]["preserved_outcomes"]
            .as_object()
            .unwrap()
            .keys()
            .filter(|p| *p != r)
        {
            let mut increments = false;
            if shifts.iter().all(|row| {
                let Some(e) = row["preserved_outcomes"].get(p) else {
                    return false;
                };
                let mut names = Set::new();
                refs(e, &mut names);
                increments |= e[0] == "OP"
                    && e[1] == "ADD"
                    && matches!(items(&e[2]), [a,b] if reg(a,p) && constant(b)==Some(1));
                names.iter().all(|s| s == p)
            }) && increments
            {
                progress.push(p.to_owned());
            }
        }
        result.push(Observed {
            candidate: Candidate {
                register: r.into(),
                width,
                input_gpio_bit: *pins.first().unwrap(),
                match_constants,
                observed_bits: bits,
                low_keep_width,
                projected_bits,
                saved_bits: width - projected_bits,
                progress_register: if progress.len() == 1 {
                    progress.pop()
                } else {
                    None
                },
            },
            bit_consumers,
        });
    }
    Ok(result)
}
