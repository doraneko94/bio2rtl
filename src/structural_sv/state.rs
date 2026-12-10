//! Read the reset and nested nonblocking assignments in original execution order.
use super::*;
use regex::Regex;
use std::sync::LazyLock;

enum Stmt<'a> {
    Assign(&'a str, &'a str),
    Block(Vec<Self>),
    If(&'a str, Box<Self>, Option<Box<Self>>),
}
struct Reader<'a>(&'a str);
impl<'a> Reader<'a> {
    fn take(&mut self, word: &str) -> bool {
        self.0 = self.0.trim_start();
        if let Some(rest) = self.0.strip_prefix(word)
            && !rest.starts_with(|c: char| c.is_alphanumeric() || c == '_' || c == '$')
        {
            self.0 = rest;
            true
        } else {
            false
        }
    }
    fn condition(&mut self) -> Result<&'a str> {
        let tail = self
            .0
            .trim_start()
            .strip_prefix('(')
            .ok_or("expected condition")?;
        let mut depth = 1;
        for (i, ch) in tail.char_indices() {
            match ch {
                '(' => depth += 1,
                ')' => depth -= 1,
                _ => {}
            }
            if depth == 0 {
                self.0 = &tail[i + 1..];
                return Ok(tail[..i].trim());
            }
        }
        Err("unclosed parenthesis".into())
    }
    fn read(&mut self) -> Result<Stmt<'a>> {
        if self.take("begin") {
            let mut stmts = Vec::new();
            while !self.take("end") {
                stmts.push(self.read()?);
            }
            return Ok(Stmt::Block(stmts));
        }
        if self.take("if") {
            let cond = self.condition()?;
            let yes = Box::new(self.read()?);
            let no = if self.take("else") {
                Some(Box::new(self.read()?))
            } else {
                None
            };
            return Ok(Stmt::If(cond, yes, no));
        }
        let (stmt, rest) = self.0.split_once(';').ok_or("unterminated statement")?;
        self.0 = rest;
        let (lhs, rhs) = stmt
            .split_once("<=")
            .ok_or_else(|| format!("unsupported procedural statement {stmt}"))?;
        Ok(Stmt::Assign(lhs.trim(), rhs.trim()))
    }
}
fn assignments<'a>(
    stmt: &Stmt<'a>,
    guard: Option<&str>,
    out: &mut Vec<(&'a str, String, &'a str)>,
) -> Result<()> {
    match stmt {
        Stmt::Assign(lhs, rhs) => out.push((lhs, guard.unwrap_or("").to_owned(), rhs)),
        Stmt::Block(xs) => {
            for x in xs {
                assignments(x, guard, out)?;
            }
        }
        Stmt::If(c, y, n) => {
            let guard = guard.ok_or("conditional reset assignment unsupported")?;
            let and = |cond: &str| {
                if guard == "1'b1" {
                    format!("({cond})")
                } else {
                    format!("(({guard}) & ({cond}))")
                }
            };
            assignments(y, Some(&and(c)), out)?;
            if let Some(no) = n {
                assignments(no, Some(&and(&format!("~({c})"))), out)?;
            }
        }
    }
    Ok(())
}
fn targets<'a>(s: &Stmt<'a>, out: &mut Set<&'a str>) {
    match s {
        Stmt::Assign(n, _) => {
            out.insert(n);
        }
        Stmt::Block(xs) => {
            for x in xs {
                targets(x, out)
            }
        }
        Stmt::If(_, a, b) => {
            targets(a, out);
            if let Some(x) = b {
                targets(x, out);
            }
        }
    }
}
pub struct StateInfo {
    pub order: Vec<String>,
    pub widths: Map<String, usize>,
    pub reset: Map<String, Vec<bool>>,
    pub next: Map<String, syntax::Expr>,
    pub buffered: Set<String>,
}
impl StateInfo {
    pub fn read(source: &str, model: &syntax::Model) -> Result<Self> {
        static ALWAYS: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"always_ff\s*@\s*\([^)]*\)\s*begin\b").unwrap());
        let start = ALWAYS.find(source).ok_or("no always_ff block")?.end() - 5;
        let Stmt::Block(body) = Reader(&source[start..]).read()? else {
            return Err("bad always_ff body".into());
        };
        let Some(Stmt::If(cond, reset, Some(normal))) = body.first() else {
            return Err("always_ff must start with reset if/else".into());
        };
        if !matches!(
            cond.split_whitespace().collect::<String>().as_str(),
            "reset" | "(reset)"
        ) {
            return Err(format!("unsupported reset condition {cond}"));
        }
        let mut resets = Vec::new();
        assignments(reset, None, &mut resets)?;
        let mut state = Self {
            order: Vec::new(),
            widths: Map::new(),
            reset: Map::new(),
            next: Map::new(),
            buffered: Set::new(),
        };
        let mut next = Map::new();
        for (r, _, rhs) in resets {
            if state.reset.contains_key(r) {
                return Err(format!("duplicate reset assignment {r}"));
            }
            let w = *model
                .widths
                .get(r)
                .ok_or_else(|| format!("reset state lacks logic declaration: {r}"))?;
            let (_, val) = syntax::number(rhs)?;
            state.order.push(r.into());
            state.widths.insert(r.into(), w);
            state
                .reset
                .insert(r.into(), (0..w).map(|i| val.bit(i as u64)).collect());
            next.insert(r, r.to_owned());
        }
        let mut updates = Vec::new();
        assignments(normal, Some("1'b1"), &mut updates)?;
        for (r, g, rhs) in updates {
            let acc = next
                .get_mut(r)
                .ok_or_else(|| format!("normal assignment to non-reset state {r}"))?;
            *acc = if matches!(
                g.split_whitespace().collect::<String>().as_str(),
                "1'b1" | "(1'b1)"
            ) {
                rhs.into()
            } else {
                format!("({g}) ? ({rhs}) : ({acc})")
            };
        }
        for (r, s) in next {
            state.next.insert(r.into(), syntax::parse(&s)?);
        }
        let items = if let Stmt::Block(xs) = normal.as_ref() {
            &xs[..]
        } else {
            std::slice::from_ref(normal.as_ref())
        };
        let mut best = None;
        for st in items {
            let Stmt::If(c, yes, Some(no)) = st else {
                continue;
            };
            let condensed: String = c
                .chars()
                .filter(|c| !c.is_whitespace() && !matches!(c, '(' | ')'))
                .collect();
            let Some(run) = condensed.strip_prefix(['!', '~']) else {
                continue;
            };
            let mut ys = Set::new();
            let mut ns = Set::new();
            targets(yes, &mut ys);
            targets(no, &mut ns);
            if ys.contains(run) && !ns.is_empty() {
                let rank = (ns.len(), run.to_owned());
                if best.as_ref().is_none_or(|(r, _)| rank > *r) {
                    ns.remove(run);
                    best = Some((rank, ns));
                }
            }
        }
        if let Some((_, bank)) = best {
            state.buffered = bank.into_iter().map(str::to_owned).collect();
        }
        Ok(state)
    }
}
