//! Expression grammar for the synthesizable Verilog emitted by the dedicated event compiler.
use super::*;
use num_bigint::BigUint;
use regex::Regex;
use std::sync::LazyLock;

#[derive(Clone, Debug)]
pub enum Expr {
    Num(usize, BigUint),
    Id(String),
    Index(Box<Self>, usize),
    Select(Box<Self>, usize, usize),
    Concat(Vec<Self>),
    Unary(String, Box<Self>),
    Binary(String, Box<Self>, Box<Self>),
    Mux(Box<Self>, Box<Self>, Box<Self>),
}
pub fn number(s: &str) -> Result<(usize, BigUint)> {
    let (width, base, digits) = if let Some((width, tail)) = s.split_once('\'') {
        let radix = match tail.as_bytes().first() {
            Some(b'b') => 2,
            Some(b'd') => 10,
            Some(b'h') => 16,
            _ => return Err(format!("unsupported literal {s}")),
        };
        (
            Some(width.parse::<usize>().map_err(|e| e.to_string())?),
            radix,
            &tail[1..],
        )
    } else {
        (None, 10, s)
    };
    let n = BigUint::parse_bytes(digits.replace('_', "").as_bytes(), base)
        .ok_or_else(|| format!("invalid integral literal {s}"))?;
    Ok((width.unwrap_or_else(|| 32.max(n.bits() as usize)), n))
}
struct Parser<'a> {
    tokens: Vec<&'a str>,
    i: usize,
}
impl<'a> Parser<'a> {
    fn pop(&mut self) -> Result<&'a str> {
        let word = *self.tokens.get(self.i).ok_or("truncated expression")?;
        self.i += 1;
        Ok(word)
    }
    fn eat(&mut self, w: &str) -> bool {
        if self.tokens.get(self.i) == Some(&w) {
            self.i += 1;
            true
        } else {
            false
        }
    }
    fn expect(&mut self, w: &str) -> Result<()> {
        if self.eat(w) {
            Ok(())
        } else {
            Err(format!("expected {w}"))
        }
    }
    fn expr(&mut self, min: u8) -> Result<Expr> {
        let op = self.pop()?;
        let mut lhs = match op {
            "~" | "!" | "-" => Expr::Unary(op.into(), Box::new(self.expr(9)?)),
            "(" => {
                let e = self.expr(0)?;
                self.expect(")")?;
                e
            }
            "{" => {
                let mut xs = Vec::new();
                if !self.eat("}") {
                    loop {
                        xs.push(self.expr(0)?);
                        if self.eat("}") {
                            break;
                        }
                        self.expect(",")?;
                    }
                }
                Expr::Concat(xs)
            }
            x if x.as_bytes()[0].is_ascii_digit() => {
                let (width, v) = number(x)?;
                Expr::Num(width, v)
            }
            x if x.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_' || c == '$') => {
                Expr::Id(x.into())
            }
            _ => return Err(format!("unexpected operand {op}")),
        };
        while self.eat("[") {
            let hi = self.pop()?.parse::<usize>().map_err(|e| e.to_string())?;
            lhs = if self.eat(":") {
                let lo = self.pop()?.parse::<usize>().map_err(|e| e.to_string())?;
                Expr::Select(Box::new(lhs), hi, lo)
            } else {
                Expr::Index(Box::new(lhs), hi)
            };
            self.expect("]")?;
        }
        while let Some(&op) = self.tokens.get(self.i) {
            if op == "?" && min == 0 {
                self.i += 1;
                let yes = self.expr(0)?;
                self.expect(":")?;
                let no = self.expr(0)?;
                lhs = Expr::Mux(Box::new(lhs), Box::new(yes), Box::new(no));
                continue;
            }
            let prec = match op {
                "||" => 1,
                "&&" => 2,
                "|" => 3,
                "^" => 4,
                "&" => 5,
                "==" | "!=" => 6,
                "<<" | ">>" => 7,
                "+" | "-" => 8,
                _ => break,
            };
            if prec < min {
                break;
            }
            self.i += 1;
            let rhs = self.expr(prec + 1)?;
            lhs = Expr::Binary(op.into(), Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }
}
pub fn parse(s: &str) -> Result<Expr> {
    static TOKEN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"\d+'[bdh][0-9a-fA-F_xXzZ]+|\d+|[a-zA-Z_$][\w$]*|==|!=|&&|\|\||<<|>>|[~!&|^+\-?:(),{}\[\]]").unwrap()
    });
    let mut tokens = Vec::new();
    let mut end = 0;
    for t in TOKEN.find_iter(s) {
        if !s[end..t.start()].trim().is_empty() {
            return Err(format!("cannot tokenize {}", s[end..].trim()));
        }
        tokens.push(t.as_str());
        end = t.end();
    }
    if !s[end..].trim().is_empty() {
        return Err(format!("cannot tokenize {}", s[end..].trim()));
    }
    let mut parser = Parser { tokens, i: 0 };
    let expr = parser.expr(0)?;
    if parser.i != parser.tokens.len() {
        return Err(format!("extra token in {s}"));
    }
    Ok(expr)
}

pub struct Model {
    pub widths: Map<String, usize>,
    pub whole: Map<String, Expr>,
    pub bits: Map<(String, usize), Expr>,
}
pub fn clean(text: &str) -> String {
    static COMMENTS: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?s:/\*.*?\*/)|//[^\n]*").unwrap());
    COMMENTS
        .replace_all(text, |c: &regex::Captures| {
            "\n".repeat(c[0].matches('\n').count())
        })
        .into_owned()
}
fn width(c: &regex::Captures) -> Result<usize> {
    let num = |i| {
        c.get(i).map_or(Ok(0usize), |x| {
            x.as_str().parse::<usize>().map_err(|e| e.to_string())
        })
    };
    num(1)?
        .abs_diff(num(2)?)
        .checked_add(1)
        .ok_or("invalid declaration width".into())
}
impl Model {
    pub fn read(source: &str) -> Result<Self> {
        static PORT: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"(?m)^\s*(?:input|output)\s+(?:logic|wire)\s*(?:\[(\d+)\s*:\s*(\d+)\])?\s+([A-Za-z_$][\w$]*)\s*[,)]").unwrap()
        });
        static DECL: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"(?m)^\s*(?:input\s+|output\s+)?(?:logic|wire)\s*(?:\[(\d+)\s*:\s*(\d+)\])?\s+([A-Za-z_$][\w$]*)\s*(?:=\s*([^;]+))?;").unwrap()
        });
        static ASSIGN: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"(?ms)^\s*assign\s+([^=;]+?)\s*=\s*(.*?);").unwrap());
        static INDEX: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"^([A-Za-z_$][\w$]*)\[(\d+)\]$").unwrap());
        let mut model = Self {
            widths: Map::new(),
            whole: Map::new(),
            bits: Map::new(),
        };
        for c in PORT.captures_iter(source) {
            model.widths.insert(c[3].into(), width(&c)?);
        }
        for c in DECL.captures_iter(source) {
            model.widths.insert(c[3].into(), width(&c)?);
            if let Some(init) = c.get(4)
                && let Ok(expr) = parse(init.as_str())
            {
                model.whole.insert(c[3].into(), expr);
            }
        }
        for c in ASSIGN.captures_iter(source) {
            let lhs = c[1].trim();
            let rhs = parse(c[2].trim())?;
            if let Some(i) = INDEX.captures(lhs) {
                model.bits.insert(
                    (
                        i[1].into(),
                        i[2].parse::<usize>().map_err(|e| e.to_string())?,
                    ),
                    rhs,
                );
            } else {
                model.whole.insert(lhs.into(), rhs);
            }
        }
        Ok(model)
    }
}

impl Expr {
    pub(super) fn identifiers(&self, names: &mut Set<String>) {
        match self {
            Self::Id(name) => {
                names.insert(name.clone());
            }
            Self::Num(..) => {}
            Self::Index(x, _) | Self::Select(x, _, _) | Self::Unary(_, x) => x.identifiers(names),
            Self::Binary(_, x, y) => {
                x.identifiers(names);
                y.identifiers(names);
            }
            Self::Mux(s, t, f) => {
                s.identifiers(names);
                t.identifiers(names);
                f.identifiers(names);
            }
            Self::Concat(xs) => {
                for x in xs {
                    x.identifiers(names);
                }
            }
        }
    }
}
impl Model {
    pub(super) fn assigned(&self) -> Set<String> {
        self.whole
            .keys()
            .chain(self.bits.keys().map(|(n, _)| n))
            .cloned()
            .collect()
    }
    pub(super) fn primary_bits(&self, assigned: &Set<String>) -> Set<String> {
        let mut names: Set<_> = self.widths.keys().cloned().collect();
        for expr in self.whole.values().chain(self.bits.values()) {
            expr.identifiers(&mut names);
        }
        names
            .difference(assigned)
            .flat_map(|n| (0..self.widths.get(n).copied().unwrap_or(1)).map(move |i| label(n, i)))
            .collect()
    }
}
