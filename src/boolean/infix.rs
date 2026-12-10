//! Python-style operator precedence for the importable Boolean expression syntax.
use super::Expr;
use regex::Regex;
use std::{iter::Peekable, sync::LazyLock};

fn constant(token: &str) -> Option<bool> {
    match token {
        "False" => return Some(false),
        "True" => return Some(true),
        _ => (),
    }
    let literal = token.replace('_', "").to_ascii_lowercase();
    for (prefix, base) in [("0x", 16), ("0o", 8), ("0b", 2)] {
        if let Some(digits) = literal.strip_prefix(prefix) {
            return match u64::from_str_radix(digits, base).ok()? {
                0 => Some(false),
                1 => Some(true),
                _ => None,
            };
        }
    }
    match literal.parse::<f64>().ok()? {
        0.0 => Some(false),
        1.0 => Some(true),
        _ => None,
    }
}

fn parse<'a>(
    tokens: &mut Peekable<impl Iterator<Item = &'a str>>,
    minimum: u8,
) -> Result<Expr, String> {
    let token = tokens.next().ok_or("expected a Boolean expression")?;
    let mut left = match token {
        "(" => {
            let value = parse(tokens, 0)?;
            if tokens.next() != Some(")") {
                return Err("missing closing parenthesis".into());
            }
            value
        }
        "~" => Expr::Not(Box::new(parse(tokens, 7)?)),
        "not" if minimum <= 3 => Expr::Not(Box::new(parse(tokens, 3)?)),
        "and" | "or" | "not" => return Err(format!("unexpected operator {token}")),
        _ if let Some(value) = constant(token) => Expr::Const(value),
        _ if token.starts_with(|c: char| c.is_alphabetic() || c == '_') => Expr::Var(token.into()),
        _ => return Err(format!("invalid Boolean operand {token}")),
    };
    while let Some(&token) = tokens.peek() {
        let precedence = match token {
            "or" => 1,
            "and" => 2,
            "|" => 4,
            "^" => 5,
            "&" => 6,
            _ => break,
        };
        if precedence < minimum {
            break;
        }
        tokens.next();
        let right = parse(tokens, precedence + 1)?;
        left = match token {
            "and" | "&" => Expr::And(vec![left, right]),
            "or" | "|" => Expr::Or(vec![left, right]),
            _ => Expr::Xor(Box::new(left), Box::new(right)),
        };
    }
    Ok(left)
}

pub(super) fn expression(text: &str) -> Result<Expr, String> {
    static TOKEN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"(?i)\s+|[\p{XID_Start}_][\p{XID_Continue}]*|0(?:x[0-9a-f_]+|o[0-7_]+|b[01_]+)|(?:[0-9][0-9_]*(?:\.[0-9_]*)?|\.[0-9][0-9_]*)(?:e[+-]?[0-9_]+)?|."
    ).unwrap()
    });
    let mut tokens = TOKEN
        .find_iter(text)
        .map(|m| m.as_str())
        .filter(|s| !s.trim().is_empty())
        .peekable();
    let result = parse(&mut tokens, 0)?;
    if let Some(token) = tokens.next() {
        return Err(format!("unexpected token {token}"));
    }
    Ok(result.canon())
}
