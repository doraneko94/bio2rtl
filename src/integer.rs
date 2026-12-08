//! Integer literals and constant expressions used in the disassembly and SSA.
use num_bigint::{BigInt, Sign};
use num_traits::ToPrimitive;
use serde::{Serialize, Serializer};
use std::fmt::Display;
use std::str::FromStr;

pub(crate) fn json_number<T: Display, S: Serializer>(value: &T, s: S) -> Result<S::Ok, S::Error> {
    serde_json::Number::from_str(&value.to_string())
        .map_err(serde::ser::Error::custom)?
        .serialize(s)
}

pub(crate) fn literal(text: &str) -> Option<BigInt> {
    let text = text.trim();
    let raw = text.strip_prefix(['+', '-']).unwrap_or(text);
    let (radix, digits) = match raw.as_bytes() {
        [b'0', b'x' | b'X', ..] => (16, &raw[2..]),
        [b'0', b'b' | b'B', ..] => (2, &raw[2..]),
        [b'0', b'o' | b'O', ..] => (8, &raw[2..]),
        _ => (10, raw),
    };
    if digits.is_empty()
        || digits.ends_with('_')
        || digits.contains("__")
        || (radix == 10 && digits.starts_with('_'))
        || !digits.chars().all(|c| c == '_' || c.is_digit(radix))
    {
        return None;
    }
    let n = BigInt::parse_bytes(digits.replace('_', "").as_bytes(), radix)?;
    if radix == 10 && digits.starts_with('0') && n.sign() != Sign::NoSign {
        return None;
    }
    Some(if text.starts_with('-') { -n } else { n })
}

struct Parser<'a>(&'a str);

impl Parser<'_> {
    fn take(&mut self, token: &str) -> bool {
        if let Some(rest) = self.0.trim_start().strip_prefix(token) {
            self.0 = rest;
            true
        } else {
            false
        }
    }

    fn atom(&mut self) -> Option<BigInt> {
        if self.take("(") {
            let n = self.expr(1)?;
            return self.take(")").then_some(n);
        }
        for op in ["-", "+", "~"] {
            if self.take(op) {
                let n = self.atom()?;
                return Some(match op {
                    "-" => -n,
                    "~" => !n,
                    _ => n,
                });
            }
        }
        let text = self.0.trim_start();
        let end = text
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .unwrap_or(text.len());
        let n = literal(&text[..end])?;
        self.0 = &text[end..];
        Some(n)
    }

    fn expr(&mut self, minimum: u8) -> Option<BigInt> {
        let mut n = self.atom()?;
        loop {
            let rest = self.0.trim_start();
            let Some((op, precedence)) = [
                ("|", 1),
                ("^", 2),
                ("&", 3),
                ("<<", 4),
                (">>", 4),
                ("+", 5),
                ("-", 5),
            ]
            .into_iter()
            .find(|(op, prec)| *prec >= minimum && rest.starts_with(op)) else {
                break;
            };
            self.0 = &rest[op.len()..];
            let rhs = self.expr(precedence + 1)?;
            n = match op {
                "+" => n + rhs,
                "-" => n - rhs,
                "&" => n & rhs,
                "|" => n | rhs,
                "^" => n ^ rhs,
                "<<" => n << rhs.to_usize()?,
                ">>" if rhs.sign() != Sign::Minus => n >> rhs.to_usize().unwrap_or(usize::MAX),
                _ => return None,
            };
        }
        Some(n)
    }
}

pub(crate) fn eval(text: &str) -> Option<BigInt> {
    let text = text.split('#').next()?.trim();
    let mut parser = Parser(text);
    let n = parser.expr(1)?;
    parser.0.trim().is_empty().then_some(n)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn evaluates_mask_and_shift_expressions_without_machine_word_truncation() {
        assert_eq!(
            eval("(0x1_00 << 120) - 1 # mask"),
            Some((BigInt::from(1) << 128) - 1)
        );
        assert_eq!(eval("32 >> 1+1 >> 1 | 1"), Some(5.into()));
        assert_eq!(eval("~0b_101 & 0o17"), Some(10.into()));
        for text in ["01", "foo", "2 * 3", "x5_1", "1<<-2", "1__0", "(2+3", ""] {
            assert_eq!(eval(text), None, "{text}");
        }
    }
}
