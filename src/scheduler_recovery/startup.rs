//! Recover reset values, register widths and entry-block initialization from frontend SV.
use super::{Map, Result};
use num_bigint::BigInt;
use num_traits::ToPrimitive;
use regex::Regex;
use serde_json::{Value, json};

fn number(raw: &str) -> Result<BigInt> {
    let cleaned = raw.trim().replace('_', "");
    let value = if let Some((width, body)) = cleaned.split_once('\'') {
        if width.is_empty() || !width.bytes().all(|b| b.is_ascii_digit()) || body.is_empty() {
            return Err(format!("invalid SV integer {raw}"));
        }
        let radix = match body.as_bytes()[0].to_ascii_lowercase() {
            b'h' => 16,
            b'd' => 10,
            b'b' => 2,
            _ => return Err(format!("invalid SV radix {raw}")),
        };
        BigInt::parse_bytes(&body.as_bytes()[1..], radix)
    } else {
        crate::integer::literal(&cleaned)
    };
    value.ok_or_else(|| format!("invalid constant integer {raw}"))
}
fn word(n: BigInt) -> u32 {
    (n & BigInt::from(u32::MAX)).to_u32().unwrap()
}
#[derive(serde::Deserialize)]
pub struct Startup {
    pub resets: Map<String, i64>,
    pub widths: Map<String, i64>,
    pub gpio: [u32; 3],
    pub wait: Option<Wait>,
}
#[derive(serde::Deserialize)]
pub struct Wait {
    equal: bool,
    mask: u32,
    value: u32,
}
impl Wait {
    pub fn expression(&self) -> Value {
        json!([
            if self.equal { "EQ" } else { "NE" },
            ["OP", "AND", [["GPIO_INPUT"], ["CONST", self.mask]]],
            ["CONST", self.value]
        ])
    }
    // Running means that the wait condition is false.
    pub fn required_level(&self, bit: u32) -> Option<u32> {
        (!self.equal && self.mask.checked_shr(bit)? & 1 != 0).then(|| (self.value >> bit) & 1)
    }
}
fn wait_predicate(sv: &str) -> Result<Wait> {
    let entry=Regex::new(r"assign\s+edge_entry_[A-Za-z0-9_]+_bb(\d+)\s*=\s*reach_entry_[A-Za-z0-9_]+\s*&\s*\(1'b1\);").unwrap().captures(sv);
    let target = entry.as_ref().map(|m| m.get(1).unwrap().as_str());
    let pat = Regex::new(
        r"assign\s+edge_sample_bb(\d+)_bb(\d+)_bb(\d+)\s*=\s*active_sample_bb(\d+)\s*&\s*\((.*)\);",
    )
    .unwrap();
    let loops: Vec<_> = pat
        .captures_iter(sv)
        .filter(|c| c[1] == c[2] && c[1] == c[3] && c[1] == c[4])
        .collect();
    let matches: Vec<_> = loops
        .iter()
        .filter(|m| target.is_none_or(|t| t == &m[1]))
        .collect();
    let m = match matches.as_slice() {
        [m] => *m,
        [] => loops.first().ok_or("missing startup wait self-loop")?,
        _ => return Err("ambiguous startup wait self-loop predicates".into()),
    };
    let mut expr = m[5].trim();
    while let Some(inner) = expr.strip_prefix('(').and_then(|s| s.strip_suffix(')')) {
        let mut depth = 0;
        for c in inner.chars() {
            match c {
                '(' => depth += 1,
                ')' => depth -= 1,
                _ => (),
            }
            if depth < 0 {
                break;
            }
        }
        if depth != 0 {
            break;
        }
        expr = inner.trim();
    }
    let mask=Regex::new(r"^\(?\s*sampled_gpio_[A-Za-z0-9_]+\s*&\s*(\d+'[hHdDbB][0-9a-fA-FxXzZ_]+)\s*\)?\s*(!=|==)\s*(\d+'[hHdDbB][0-9a-fA-FxXzZ_]+)$").unwrap();
    let c = mask
        .captures(expr)
        .ok_or_else(|| format!("unsupported startup wait predicate {expr}"))?;
    Ok(Wait {
        equal: &c[2] == "==",
        mask: word(number(&c[1])?),
        value: word(number(&c[3])?),
    })
}
impl Startup {
    pub fn read(sv: &str, polling: bool) -> Result<Self> {
        let reset = Regex::new(r"(?s)if\s*\(reset\)\s*begin(.*?)\n\s*end\s+else\s+begin")
            .unwrap()
            .captures(sv)
            .ok_or("cannot locate semantic SV reset branch")?;
        let assign = Regex::new(r"(?m)^\s*([A-Za-z_][A-Za-z0-9_]*)\s*<=\s*([^;]+);").unwrap();
        let resets: Map<String, i64> = assign
            .captures_iter(&reset[1])
            .filter_map(|m| Some((m[1].into(), number(&m[2]).ok()?.to_i64()?)))
            .collect();
        let mut widths = Map::new();
        for (suffix, overwrite) in [("_storage", true), ("", false)] {
            let decl = Regex::new(&format!(
                r"logic\s*\[(\d+)\s*:\s*(\d+)\]\s+sem_([A-Za-z0-9_]+){suffix}\s*;"
            ))
            .unwrap();
            for m in decl.captures_iter(sv) {
                let hi: i64 = m[1].parse().map_err(|_| "invalid width")?;
                let lo: i64 = m[2].parse().map_err(|_| "invalid width")?;
                let w = (hi - lo).abs() + 1;
                if overwrite {
                    widths.insert(m[3].to_owned(), w);
                } else {
                    widths.entry(m[3].into()).or_insert(w);
                }
            }
        }
        let block =
            Regex::new(r"(?s)if\s*\(reach_entry_[A-Za-z0-9_]+\)\s*begin(.*?)\n\s*end").unwrap();
        let blocks: Vec<_> = block
            .captures_iter(sv)
            .map(|m| m.get(1).unwrap().as_str())
            .collect();
        let mask_write = Regex::new(r"\bgpio_mask_next\s*=").unwrap();
        let gpio_write = Regex::new(r"\bgpio_(?:mask|data|direction)_next\s*=").unwrap();
        let body = blocks
            .iter()
            .find(|b| mask_write.is_match(b))
            .or_else(|| blocks.iter().find(|b| gpio_write.is_match(b)))
            .copied()
            .unwrap_or("");
        let fields = ["gpio_mask_next", "gpio_data_next", "gpio_direction_next"];
        let mut gpio = std::array::from_fn(|i| {
            resets
                .get(fields[i].strip_suffix("_next").unwrap())
                .copied()
                .map(|v| v as u32)
                .unwrap_or(if i == 0 { u32::MAX } else { 0 })
        });
        let write =
            Regex::new(r"^\s*(gpio_mask_next|gpio_data_next|gpio_direction_next)\s*=\s*(.*);\s*$")
                .unwrap();
        let token=Regex::new(r"\d+'[hHdDbB][0-9a-fA-FxXzZ_]+|\b(?:gpio_mask_next|gpio_data_next|gpio_direction_next)\b").unwrap();
        for line in body.lines() {
            let Some(m) = write.captures(line) else {
                continue;
            };
            let source = &m[2];
            let mut expr = String::new();
            let mut pos = 0;
            for t in token.find_iter(source) {
                expr.push_str(&source[pos..t.start()]);
                if let Some(i) = fields.iter().position(|&f| f == t.as_str()) {
                    expr.push_str(&gpio[i].to_string());
                } else {
                    expr.push_str(&number(t.as_str())?.to_string());
                }
                pos = t.end();
            }
            expr.push_str(&source[pos..]);
            gpio[fields.iter().position(|&s| s == &m[1]).unwrap()] = word(
                crate::integer::eval(&expr)
                    .ok_or_else(|| format!("unsupported startup SV expression {source}"))?,
            );
        }
        Ok(Self {
            resets,
            widths,
            gpio,
            wait: if polling {
                Some(wait_predicate(sv)?)
            } else {
                None
            },
        })
    }
}
