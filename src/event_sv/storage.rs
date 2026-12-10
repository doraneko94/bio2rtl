//! Architectural register views, their physical bit positions, and reset/load wiring.
use super::expr::Renderer;
use super::{Map, Result, Set, Value, int, items, name};
use crate::semantic_json::{array, ints, names};
use std::fmt::Write;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Direct,
    Narrow,
    Packed,
    Constant,
    Derived,
    Elided,
}
pub(super) struct Register<'a> {
    pub id: &'a str,
    pub width: i64,
    pub bits: Vec<i64>,
    pub row: &'a Value,
    pub plan: &'a Value,
    kind: Kind,
    size: i64,
}
fn mask(width: i64) -> u64 {
    1u64.checked_shl(width as u32).map_or(u64::MAX, |n| n - 1)
}
fn lookup<'a>(rows: &Map<&str, &'a Value>, k: &str) -> Result<&'a Value> {
    rows.get(k)
        .copied()
        .ok_or_else(|| format!("missing storage for {k}"))
}
pub fn read<'a>(ir: &'a Value) -> Result<Vec<Register<'a>>> {
    let storage: Map<_, _> = array(&ir["storage_optimization"]["register_storage"])?
        .iter()
        .map(|p| Ok((name(&p["register"])?, p)))
        .collect::<Result<_>>()?;
    array(&ir["architectural_registers"])?
        .iter()
        .map(|row| {
            let id = name(&row["id"])?;
            let width = int(&row["width"])?;
            let plan = lookup(&storage, id)?;
            let size = int(&plan["storage_bits"])?;
            let (kind, bits) = match name(&plan["storage_kind"])? {
                "DIRECT" => (Kind::Direct, (0..width).collect()),
                "NARROW_ZERO_EXTEND" => (Kind::Narrow, (0..size).collect()),
                "PACKED_MASK_BITS" => (Kind::Packed, ints(&plan["stored_bits"])?),
                "CONST" => (Kind::Constant, vec![]),
                "DERIVED_EXPR" => (Kind::Derived, vec![]),
                "PHASE_LOCAL_ELIDED" => (Kind::Elided, vec![]),
                other => return Err(format!("unsupported storage kind {other}")),
            };
            Ok(Register {
                id,
                width,
                bits,
                row,
                plan,
                kind,
                size,
            })
        })
        .collect()
}
pub fn declarations(
    regs: &[Register],
    render: &Renderer,
    bitwise: bool,
    sv: &mut String,
) -> Result<()> {
    for r in regs {
        let id = r.id;
        let hi = r.width - 1;
        let w = r.width;
        let sh = r.size - 1;
        let suffix = r.suffix();
        match r.kind {
            Kind::Constant => {
                let v = int(&r.plan["constant_value"])? as u64 & mask(w);
                writeln!(sv, "wire [{hi}:0] r_{id} = {w}'d{v};").unwrap();
            }
            Kind::Direct => {
                let next = if bitwise {
                    String::new()
                } else {
                    format!(", n_{id}")
                };
                writeln!(sv, "logic [{hi}:0] r_{id}{next};").unwrap();
            }
            Kind::Narrow | Kind::Packed => {
                writeln!(sv, "logic [{sh}:0] r_{id}{suffix};").unwrap();
                if !bitwise {
                    writeln!(sv, "logic [{hi}:0] n_{id};").unwrap();
                }
                let rhs = if r.kind == Kind::Packed {
                    let mut terms: Vec<_> = r
                        .bits
                        .iter()
                        .enumerate()
                        .map(|(i, b)| format!("({{{hi}'b0, r_{id}_packed[{i}]}} << {b})"))
                        .collect();
                    let mut ones = 0u64;
                    for b in items(&r.plan["constant_one_bits"]) {
                        ones |= 1u64
                            .checked_shl(int(b)? as u32)
                            .ok_or("constant bit position outside word")?;
                    }
                    if ones != 0 {
                        terms.push(format!("{w}'d{}", ones & mask(w)));
                    }
                    if terms.is_empty() {
                        format!("{w}'d0")
                    } else {
                        terms.join(" | ")
                    }
                } else if w == r.size {
                    format!("r_{id}_store")
                } else {
                    format!("{{{}'d0, r_{id}_store}}", w - r.size)
                };
                writeln!(sv, "wire [{hi}:0] r_{id} = {rhs};").unwrap();
            }
            Kind::Derived | Kind::Elided => (),
        }
    }
    let mut pending: Set<_> = regs
        .iter()
        .filter(|r| r.kind == Kind::Derived)
        .map(|r| r.id)
        .collect();
    while !pending.is_empty() {
        let before = pending.len();
        for r in regs.iter().filter(|r| r.kind == Kind::Derived) {
            if !pending.contains(r.id) {
                continue;
            }
            if !r.plan["derived_from"].is_null()
                && names(&r.plan["derived_from"])?
                    .iter()
                    .any(|dep| dep != r.id && pending.contains(dep.as_str()))
            {
                continue;
            }
            writeln!(
                sv,
                "wire [{}:0] r_{} = {};",
                r.width - 1,
                r.id,
                render.render(&r.plan["derived_expression"])?
            )
            .unwrap();
            pending.remove(r.id);
        }
        if before == pending.len() {
            return Err(format!("cyclic derived storage dependency {pending:?}"));
        }
    }
    Ok(())
}
impl Register<'_> {
    pub fn physical(&self) -> bool {
        matches!(self.kind, Kind::Direct | Kind::Narrow | Kind::Packed)
    }
    pub fn elided(&self) -> bool {
        self.kind == Kind::Elided
    }
    pub fn suffix(&self) -> &'static str {
        match self.kind {
            Kind::Narrow => "_store",
            Kind::Packed => "_packed",
            _ => "",
        }
    }
    pub fn reset(&self, raw: i64, sv: &mut String) -> Result<()> {
        let (w, v) = if self.kind == Kind::Packed {
            let mut packed = 0u64;
            for (i, b) in self.bits.iter().enumerate() {
                let bit = (raw as u64)
                    .checked_shr(*b as u32)
                    .ok_or("invalid packed bit index")?
                    & 1;
                packed |= bit
                    .checked_shl(i as u32)
                    .ok_or("invalid packed storage width")?;
            }
            (self.bits.len() as i64, packed)
        } else {
            let w = if self.kind == Kind::Narrow {
                self.size
            } else {
                self.width
            };
            (w, raw as u64 & mask(w))
        };
        writeln!(sv, "        r_{}{} <= {w}'d{v};", self.id, self.suffix()).unwrap();
        Ok(())
    }
    pub fn load(&self, bitwise: bool, sv: &mut String) {
        let id = self.id;
        let suffix = self.suffix();
        let rhs = if bitwise {
            format!("d_{id}{suffix}")
        } else {
            match self.kind {
                Kind::Narrow => format!("n_{id}[{}:0]", self.size - 1),
                Kind::Packed => format!(
                    "{{{}}}",
                    self.bits
                        .iter()
                        .rev()
                        .map(|b| format!("n_{id}[{b}]"))
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
                _ => format!("n_{id}"),
            }
        };
        writeln!(sv, "            r_{id}{suffix} <= {rhs};").unwrap();
    }
}
