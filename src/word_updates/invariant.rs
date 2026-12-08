//! Conservative bit invariants for successive applications of a register transfer.
//! Each bit can be fixed Low, fixed High, or free. Widening monotonically drops
//! fixed bits; a separate base/step SAT miter checks the inferred invariant.
use super::expressions::{Expr, Graph};
use serde::Serialize;
use std::fmt::Write;

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
pub(super) struct Bits {
    pub ones: u32,
    pub possible: u32,
}
pub(super) const ANY: Bits = Bits {
    ones: 0,
    possible: u32::MAX,
};
const BOOL: Bits = Bits {
    ones: 0,
    possible: 1,
};
impl Bits {
    pub(super) fn exact(x: u32) -> Self {
        Self {
            ones: x,
            possible: x,
        }
    }
    pub(super) fn join(self, b: Self) -> Self {
        Self {
            ones: self.ones & b.ones,
            possible: self.possible | b.possible,
        }
    }
    fn inverse(self) -> Self {
        Self {
            ones: !self.possible,
            possible: !self.ones,
        }
    }
    fn and(self, b: Self) -> Self {
        Self {
            ones: self.ones & b.ones,
            possible: self.possible & b.possible,
        }
    }
    fn or(self, b: Self) -> Self {
        Self {
            ones: self.ones | b.ones,
            possible: self.possible | b.possible,
        }
    }
    pub fn restricted(self, wire: &str) -> String {
        if self == ANY {
            return wire.into();
        }
        format!(
            "(({wire} & 32'h{:08x}) | 32'h{:08x})",
            self.possible, self.ones
        )
    }
}
// Unsigned guarded increment, commonly encoded as arithmetic followed by
// an all-ones predicate mask. If x < limit then x + 1 <= limit, including
// when limit is u32::MAX. The false arm is zero.
fn increment_bound(g: &Graph, values: &[Bits], sum: usize, mask: usize) -> Option<u32> {
    let Expr::Binary("sub", zero, pred) = g.nodes[mask] else {
        return None;
    };
    let Expr::Binary("ltu", x, limit) = g.nodes[pred] else {
        return None;
    };
    let Expr::Binary("add", a, b) = g.nodes[sum] else {
        return None;
    };
    if !matches!(g.nodes[zero], Expr::Constant(0))
        || !(a == x && matches!(g.nodes[b], Expr::Constant(1))
            || b == x && matches!(g.nodes[a], Expr::Constant(1)))
    {
        return None;
    }
    Some(
        u32::MAX
            .checked_shr(values[limit].possible.leading_zeros())
            .unwrap_or(0),
    )
}
pub(super) fn evaluate(g: &Graph, input: &[Bits]) -> Vec<Bits> {
    let mut nodes = Vec::<Bits>::new();
    for node in &g.nodes {
        let b = match *node {
            Expr::Constant(v) => Bits::exact(v),
            Expr::Register(r) => input[r as usize],
            Expr::Select(c, t, f) => {
                if nodes[c].possible == 0 {
                    nodes[f]
                } else if nodes[c].ones != 0 {
                    nodes[t]
                } else {
                    nodes[t].join(nodes[f])
                }
            }
            Expr::Binary(op, l, r) => {
                let (a, b) = (nodes[l], nodes[r]);
                match op {
                    _ if a.ones == a.possible && b.ones == b.possible => {
                        Bits::exact(super::expressions::constant_binary(op, a.ones, b.ones))
                    }
                    "and" => {
                        let mut result = a.and(b);
                        if let Some(mask) = increment_bound(g, &nodes, l, r)
                            .or_else(|| increment_bound(g, &nodes, r, l))
                        {
                            result.possible &= mask;
                        }
                        result
                    }
                    "or" => a.or(b),
                    "xor" => a.and(b.inverse()).or(a.inverse().and(b)),
                    "both" | "either" | "eq" | "ne" | "lts" | "ltu" => BOOL,
                    "shr" | "shl" | "sar" if b.ones & 31 == b.possible & 31 => {
                        let shift = |x: u32| match op {
                            "shl" => x << (b.ones & 31),
                            "shr" => x >> (b.ones & 31),
                            _ => (x as i32 >> (b.ones & 31)) as u32,
                        };
                        Bits {
                            ones: shift(a.ones),
                            possible: shift(a.possible),
                        }
                    }
                    _ => ANY,
                }
            }
        };
        nodes.push(b);
    }
    nodes
}
pub(super) fn infer(
    init: &Graph,
    initial: [usize; 16],
    step: &Graph,
    next: [usize; 16],
    live: &[u8],
) -> [Bits; 16] {
    let values = evaluate(init, &[ANY; 16]);
    let mut state = [ANY; 16];
    for &r in live {
        let i = r as usize;
        state[i] = values[initial[i]];
    }
    loop {
        let values = evaluate(step, &state);
        let mut updated = state;
        for &r in live {
            let i = r as usize;
            updated[i] = state[i].join(values[next[i]]);
        }
        if updated == state {
            return state;
        }
        state = updated;
    }
}
pub(super) fn property(live: &[u8], bounds: &[Bits; 16]) -> String {
    let ins = (1..16)
        .map(|r| format!("input [31:0] x{r}"))
        .collect::<Vec<_>>();
    let mut s = format!("module invariant({}, output ok);\n", ins.join(","));
    for m in ["initial_words", "gold_step", "reduced_step"] {
        let mut ports = (1..16).map(|r| format!(".x{r}(x{r})")).collect::<Vec<_>>();
        for &r in live {
            writeln!(s, "wire [31:0] {m}_{r};").unwrap();
            ports.push(format!(".next_x{r}({m}_{r})"));
        }
        writeln!(s, "{m} inst_{m}({});", ports.join(",")).unwrap();
    }
    let member = |prefix: &str| {
        live.iter()
            .map(|&r| {
                let n = format!("{prefix}{r}");
                format!("({n} == {})", bounds[r as usize].restricted(&n))
            })
            .collect::<Vec<_>>()
            .join(" && ")
    };
    let equal = live
        .iter()
        .map(|r| format!("gold_step_{r}==reduced_step_{r}"))
        .collect::<Vec<_>>()
        .join(" && ");
    writeln!(
        s,
        "assign ok = ({}) && (!({}) || (({}) && ({})));\nendmodule",
        member("initial_words_"),
        member("x"),
        member("gold_step_"),
        equal
    )
    .unwrap();
    s
}
