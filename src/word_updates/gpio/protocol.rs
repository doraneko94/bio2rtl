//! Specialize two polling boundaries into one request-driven event circuit.
//! The protocol selects the sampling edge. Data, masks, directions and reset
//! values come from the executable. SAT is required before specialization.
use super::*;
use crate::word_updates::{
    invariant::{self, ANY, Bits},
    mapping,
};
use mapping::Result as ProofResult;
use std::path::Path;

pub(super) fn live_at_reads(p: &Program) -> BTreeMap<u64, BTreeSet<usize>> {
    let mut live: BTreeMap<_, _> = p.code.keys().map(|&pc| (pc, BTreeSet::new())).collect();
    loop {
        let mut changed = false;
        for (&pc, b) in p.code.iter().rev() {
            let mut input: BTreeSet<usize> = b
                .successors
                .iter()
                .flat_map(|to| live[to].iter().copied())
                .collect();
            let ops = &b.code.1;
            let branch = matches!(ops.last(), Some(Operand::Address(_))) && b.code.0 != "jal";
            let store = matches!(b.code.0, "sb" | "sh" | "sw");
            if !branch
                && !store
                && let Some(Operand::Reg(r)) = ops.first()
            {
                input.remove(&(*r as usize));
            }
            for arg in if branch || store { &ops[..] } else { &ops[1..] } {
                if let Operand::Reg(r @ 1..=15) | Operand::Mem(_, r @ 1..=15) = arg {
                    input.insert(*r as usize);
                }
            }
            if live[&pc] != input {
                live.insert(pc, input);
                changed = true;
            }
        }
        if !changed {
            return live;
        }
    }
}
pub(super) struct Design<'a> {
    pub(super) ready: &'a Segment,
    pub(super) busy: &'a Segment,
    pub(super) boot: &'a Segment,
    pub(super) req: u8,
    pub(super) ack: u8,
    pub(super) live: BTreeSet<usize>,
    pub(super) initial: [u32; WORDS],
    pub(super) bounds: [Bits; WORDS],
}
pub(super) fn literal(v: u32) -> String {
    format!("32'h{v:08x}")
}
fn init_inputs(i: usize) -> String {
    match i {
        DATA | OE => literal(0),
        MASK => literal(u32::MAX),
        _ => port(i),
    }
}
pub(super) fn instance(s: &Segment, name: &str, input: impl Fn(usize) -> String) -> String {
    let mut v = String::new();
    let mut args = (1..=SAMPLE as usize)
        .map(|i| format!(".{}({})", port(i), input(i)))
        .collect::<Vec<_>>();
    for n in (1..WORDS)
        .map(|i| format!("next_{}", port(i)))
        .chain(["next_pc", "changes", "covered"].map(str::to_owned))
    {
        writeln!(v, "wire [31:0] {name}_{n};").unwrap();
        args.push(format!(".{n}({name}_{n})"));
    }
    writeln!(v, "sample_{:x} {name}({});", s.start, args.join(",")).unwrap();
    v
}
impl<'a> Design<'a> {
    fn new(p: &Program, segments: &'a [Segment], req: u8, ack: u8) -> ProofResult<Self> {
        if req >= 32 || ack >= 32 || req == ack {
            return Err("invalid request/acknowledge pins".into());
        }
        if p.reads.len() != 2 || p.reads.contains(&0) {
            return Err(
                "UNSUPPORTED: handshake requires boot and two GPIO polling boundaries".into(),
            );
        }
        let boot = &segments[0];
        if boot.targets.len() != 1 {
            return Err("ambiguous initial polling boundary".into());
        }
        let ready_pc = *boot.targets.first().unwrap();
        let ready = segments.iter().find(|s| s.start == ready_pc).unwrap();
        let busy = segments
            .iter()
            .find(|s| s.start != ready_pc && s.start != 0)
            .unwrap();
        let liveness = live_at_reads(p);
        let mut live: BTreeSet<_> = liveness[&ready.start]
            .union(&liveness[&busy.start])
            .copied()
            .collect();
        live.extend([DATA, OE, MASK]);
        let mut args = [ANY; 20];
        args[DATA] = Bits::exact(0);
        args[OE] = Bits::exact(0);
        args[MASK] = Bits::exact(u32::MAX);
        let boot_values = invariant::evaluate(&boot.graph, &args);
        let mut initial = [0; WORDS];
        for &i in &live {
            let b = boot_values[boot.end.words[i]];
            if b.ones != b.possible {
                return Err(format!("UNSUPPORTED: boot value of {} is not fixed", port(i)).into());
            }
            initial[i] = b.ones;
        }
        if initial[OE] & (1 << ack) == 0
            || initial[OE] & (1 << req) != 0
            || initial[DATA] & (1 << ack) != 0
        {
            return Err("boot does not establish a driven Low ACK and an input REQ".into());
        }
        let mut bounds = [ANY; WORDS];
        for &i in &live {
            bounds[i] = Bits::exact(initial[i]);
        }
        loop {
            let old = bounds;
            for s in [ready, busy] {
                args[..WORDS].copy_from_slice(&old);
                let nodes = invariant::evaluate(&s.graph, &args);
                for &i in &live {
                    bounds[i] = bounds[i].join(nodes[s.end.words[i]]);
                }
            }
            if bounds == old {
                break;
            }
        }
        Ok(Self {
            ready,
            busy,
            boot,
            req,
            ack,
            live,
            initial,
            bounds,
        })
    }
    pub(super) fn step_input(&self, i: usize, high: bool, specialize: bool) -> String {
        let ack = 1u32 << self.ack;
        let req = 1u32 << self.req;
        if i == SAMPLE as usize {
            return format!(
                "((gpio_sample & {}) | {})",
                literal(!req),
                literal(if high { req } else { 0 })
            );
        }
        if specialize && !self.live.contains(&i) {
            return literal(0);
        }
        let x = self.bounds[i].restricted(&port(i));
        if i == DATA {
            // ACK at entry is Low in the ready poll, High in the release poll.
            return format!(
                "(({x} & {}) | (phase ? {} : 32'd0))",
                literal(!ack),
                literal(ack)
            );
        }
        x
    }
    fn obligations(&self) -> String {
        let ports = (1..=SAMPLE as usize)
            .map(|i| format!("input [31:0] {}", port(i)))
            .collect::<Vec<_>>()
            .join(",");
        let mut v = format!("module obligation({ports},input phase, output ok);\n");
        v.push_str(&instance(self.boot, "boot", init_inputs));
        // phase is the current polling boundary. All data and samples range
        // over arbitrary words admitted by the inductive invariant.
        let mut tests = vec![format!(
            "boot_covered==1 && boot_next_pc=={} && boot_changes==1",
            self.ready.start
        )];
        for &i in &self.live {
            tests.push(format!(
                "boot_next_{}=={}",
                port(i),
                literal(self.initial[i])
            ));
        }
        for (label, s, busy, high) in [
            ("idle", self.ready, false, false),
            ("take", self.ready, false, true),
            ("hold", self.busy, true, true),
            ("release", self.busy, true, false),
        ] {
            v.push_str(&instance(s, label, |i| self.step_input(i, high, false)));
            let n = |i| format!("{label}_next_{}", port(i));
            let en = if busy { "phase" } else { "!phase" };
            let target = if high {
                self.busy.start
            } else {
                self.ready.start
            };
            let mut terms = vec![
                format!(
                    "{label}_covered==1 && {label}_next_pc=={target} && {label}_changes=={}",
                    u8::from(high != busy)
                ),
                format!(
                    "{}=={} && {}=={}",
                    n(OE),
                    literal(self.initial[OE]),
                    n(MASK),
                    literal(self.initial[MASK])
                ),
                format!("{}[{}]==1'b{}", n(DATA), self.ack, u8::from(high)),
            ];
            for &i in &self.live {
                let b = self.bounds[i];
                terms.push(format!(
                    "({} & {})=={}",
                    n(i),
                    literal(!(b.ones ^ b.possible)),
                    literal(b.ones)
                ));
                if label != "take" {
                    let old = self.step_input(i, high, false);
                    if i == DATA && label == "release" {
                        terms.push(format!(
                            "{}==({old} & {})",
                            n(i),
                            literal(!(1u32 << self.ack))
                        ));
                    } else {
                        terms.push(format!("{}=={old}", n(i)));
                    }
                }
            }
            if label == "take" {
                v.push_str(&instance(s, "reduced", |i| self.step_input(i, true, true)));
                for &i in &self.live {
                    terms.push(format!("{}==reduced_next_{}", n(i), port(i)));
                }
            }
            tests.push(format!("(!({en}) || ({}))", terms.join(" && ")));
        }
        writeln!(v, "assign ok={};\nendmodule", tests.join(" && ")).unwrap();
        v
    }
}
pub(super) fn run(
    p: &Program,
    s: &[Segment],
    req: u8,
    ack: u8,
    exe: &Path,
    out: &Path,
) -> ProofResult<()> {
    let dir = out.join("handshake");
    fs::create_dir_all(&dir)?;
    fs::write(dir.join("result.json"), "{\"status\":\"INCOMPLETE\"}\n")?;
    let exe = if exe.components().count() > 1 {
        exe.canonicalize()?
    } else {
        exe.to_owned()
    };
    let design = Design::new(p, s, req, ack)?;
    fs::write(dir.join("obligations.v"), design.obligations())?;
    let t = mapping::yosys(
        &exe,
        &dir,
        "prove_control",
        "read_verilog ../transfers.v obligations.v\nhierarchy -check -top obligation\nproc\nflatten\nopt\ncheck -assert\nsat -verify -prove ok 1 -show-inputs -dump_json control-failure.json\n",
    )?;
    let mapped = super::circuit::compile(&design, &dir, &exe)?;
    let doc = json!({"mapped_event_circuit":mapped,"control_and_connection":"PASS","official_rtl_to_instruction_model":"NOT_PROVED","scope":"Induction at GPIO reads on the decoded instruction model. Boot to ready, idle and held-request stutters, one observable publication followed by one release, and a next ready boundary. Any stable sampled payload, independent arbitrary entry temporaries. Retired-instruction bounds require a separately justified progressing machine.","request":req,"ack":ack,"live_words":design.live.iter().map(|i|port(*i)).collect::<Vec<_>>(),"initial":design.initial,"bounds":design.bounds,"control_sat_seconds":t});
    fs::write(
        dir.join("result.json"),
        serde_json::to_string_pretty(&doc)? + "\n",
    )?;
    Ok(())
}
