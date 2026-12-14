//! Closed, input-independent GPIO orbits in instruction retirement order.
use super::*;

pub(crate) struct PulseTrain {
    pub pin: u8,
    pub period: usize,
    pub high: usize,
    pub prefix: usize,
    pub entry_pc: u64,
    pub first_drive: usize,
    pub first_high: usize,
    // (retirements since entry, DATA, OE), including the initial pad values.
    pub transitions: Vec<(usize, u32, u32)>,
}

fn constant(g: &Graph, id: usize) -> Option<u32> {
    match g.nodes[id] {
        Expr::Constant(v) => Some(v),
        _ => None,
    }
}

pub(crate) fn pulse_train(dis: &Disassembly) -> Option<PulseTrain> {
    let p = Program::new(dis).ok()?;
    if !p.reads.is_empty() {
        return None;
    }
    let mut g = Graph::default();
    let zero = g.constant(0);
    let mut s = State {
        words: std::array::from_fn(|i| match i {
            1..=15 => g.add(Expr::Register(i as u8)),
            MASK => g.constant(u32::MAX),
            _ => zero,
        }),
        enable: g.constant(1),
        changes: zero,
        longest: 0,
    };
    let mut seen = BTreeMap::new();
    let mut pads = Vec::new();
    let mut pc = 0;
    // Equality includes the PC, all register expressions, DATA, OE and mask.
    // A repeated output alone does not establish an indefinitely repeating source.
    let prefix = loop {
        if let Some(&start) = seen.get(&(pc, s.words)) {
            break start;
        }
        if pads.len() == 4096 {
            return None;
        }
        seen.insert((pc, s.words), pads.len());
        pads.push((constant(&g, s.words[DATA])?, constant(&g, s.words[OE])?));
        let b = p.code.get(&pc)?;
        let action = evaluate(&mut g, &b.code, |r| {
            s.words
                .get(r as usize)
                .copied()
                .filter(|_| r < 16)
                .ok_or_else(|| format!("external read at {pc:#x}"))
        })
        .ok()?;
        let mut edge = 0;
        match action {
            Action::Continue => (),
            Action::Write(r, v) => {
                write_word(&mut g, &mut s, r, v).ok()?;
            }
            Action::Branch(c) if b.successors.len() > 1 => {
                edge = usize::from(constant(&g, c)? == 0);
            }
            Action::Branch(_) => (),
        }
        pc = *b.successors.get(edge)?;
    };
    let drive = pads.iter().fold(0, |mask, &(_, oe)| mask | oe);
    if drive.count_ones() != 1 {
        return None;
    }
    let cycle = &pads[prefix..];
    if !cycle.iter().all(|&(_, oe)| oe == drive) {
        return None;
    }
    let bit = |&(data, oe): &(u32, u32)| data & oe & drive != 0;
    let rising_edges = (0..cycle.len())
        .filter(|&i| !bit(&cycle[i]) && bit(&cycle[(i + 1) % cycle.len()]))
        .count();
    if rising_edges != 1 {
        return None;
    }
    Some(PulseTrain {
        pin: drive.trailing_zeros() as u8,
        period: cycle.len(),
        high: cycle.iter().filter(|p| bit(p)).count(),
        prefix,
        entry_pc: pc,
        first_drive: pads.iter().position(|&(_, oe)| oe != 0)?,
        first_high: pads.iter().position(bit)?,
        transitions: pads
            .iter()
            .enumerate()
            .filter(|(i, p)| *i == 0 || pads[*i - 1] != **p)
            .map(|(i, &(data, oe))| (i, data, oe))
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    const BLINK: &str = include_str!("../../../tests/fixtures/stock-bio/blink.dis");
    fn recover(source: &str) -> Option<PulseTrain> {
        pulse_train(&crate::disassembly::parse(source).unwrap())
    }

    #[test]
    fn different_loop_lengths_and_gpio_change_the_proved_waveform() {
        let changed = BLINK
            .replace("00200537", "00100537")
            .replace("x10,0x200", "x10,0x100")
            .replace("4629", "4615")
            .replace("x12,10", "x12,5")
            .replace("46a9", "468d")
            .replace("x13,10", "x13,3");
        let p = recover(&changed).unwrap();
        assert_eq!((p.pin, p.high, p.period - p.high), (20, 17, 12));
    }

    #[test]
    fn constant_output_external_reads_uncertain_branches_and_budget_do_not_prove_a_period() {
        for source in [
            BLINK
                .replace("8b2a", "8baa")
                .replace("gpset,x10", "gpclrn,x10"),
            BLINK.replace(
                "4581                \tli\tx11,0",
                "85d6                \tmv\tx11,gpio",
            ),
            BLINK.replace(
                "4581                \tli\tx11,0",
                "8586                \tmv\tx11,x1",
            ),
            BLINK.replace(
                "4629                \tli\tx12,10",
                "567d                \tli\tx12,-1",
            ),
        ] {
            assert_ne!(source, BLINK);
            assert!(recover(&source).is_none());
        }
    }
}
