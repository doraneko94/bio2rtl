//! Compile the transitive cone of observable sampled bits to a straight-line
//! update. The bit functions and initial values come from the compiler transfer.
use super::*;
use crate::word_updates::gpio::functions::{Sample, sample_variable};
use std::fmt::Write as _;

pub(super) struct Kernel {
    body: String,
    pub(super) packages: Option<super::discrete_capture::PackagePlan>,
    pub(super) inputs: BTreeSet<usize>,
    pub(super) outputs: BTreeSet<usize>,
    pub(super) decisions: Option<usize>,
    pub(super) packed_state_bits: usize,
    pub(super) packed_state_words: usize,
    word_operations: Option<usize>,
}

impl Kernel {
    pub(super) fn from_words(w: crate::word_updates::gpio::WordKernel) -> Self {
        let pins = |mask: u32| (0..32).filter(|i| mask >> i & 1 != 0).collect();
        Self {
            body: w.body,
            packages: None,
            inputs: pins(w.inputs),
            outputs: pins(w.outputs),
            decisions: None,
            packed_state_bits: 0,
            packed_state_words: 0,
            word_operations: Some(w.operators),
        }
    }
    pub(super) fn extract(s: &mut Sample) -> Option<Self> {
        if (0..32).any(|p| s.oe[p] != ((s.initial_oe >> p) & 1) as usize) {
            return None;
        }
        let outputs: BTreeSet<_> = (0..32).filter(|p| s.oe[*p] == 1).collect();
        if outputs.is_empty() {
            return None;
        }
        let mut pending: Vec<_> = outputs
            .iter()
            .map(|&p| (super::super::word_updates::gpio::DATA, p))
            .collect();
        let mut state = BTreeSet::new();
        let mut inputs = BTreeSet::new();
        let mut nodes = BTreeMap::new();
        while let Some((word, bit)) = pending.pop() {
            if !state.insert((word, bit)) {
                continue;
            }
            let mut cone = vec![s.next[word][bit]];
            while let Some(id) = cone.pop() {
                if nodes.contains_key(&id) {
                    continue;
                }
                if let Some((var, low, high)) = s.bdd.decision(id) {
                    let (r, b, is_input) = sample_variable(var);
                    let term = if is_input {
                        inputs.insert(b);
                        format!("input >> {b}")
                    } else {
                        pending.push((r, b));
                        format!("w{r} >> {b}")
                    };
                    nodes.insert(id, format!("(({term}) & 1u) ? b{high} : b{low}"));
                    cone.extend([low, high]);
                }
            }
        }
        if !inputs.is_disjoint(&outputs) {
            return None;
        }
        let mut masks = BTreeMap::<usize, u32>::new();
        for &(r, b) in &state {
            *masks.entry(r).or_default() |= 1u32 << b;
        }
        let mut body = String::from("#include <stdint.h>\n");
        for (&r, &mask) in &masks {
            writeln!(body, "static uint32_t w{r} = {}u;", s.initial[r] & mask).unwrap();
        }
        writeln!(
            body,
            "uint32_t bio_output(void) {{ return w{} & {}u; }}",
            crate::word_updates::gpio::DATA,
            s.initial_oe
        )
        .unwrap();
        body.push_str("void bio_step(uint32_t input) {\n    const unsigned b0=0, b1=1;\n");
        for (id, expr) in &nodes {
            writeln!(body, "    const unsigned b{id} = {expr};").unwrap();
        }
        for &r in masks.keys() {
            let terms: Vec<_> = state
                .range((r, 0)..=(r, 31))
                .map(|&(_, b)| format!("((uint32_t)b{} << {b})", s.next[r][b]))
                .collect();
            writeln!(body, "    w{r} = {};", terms.join(" | ")).unwrap();
        }
        body.push_str("}\n");
        let packages =
            super::discrete_capture::PackagePlan::observable(s, &state, nodes.keys(), &outputs);
        // Both forms compute the same transfer. Prefer fewer IR operations
        // only when the word lowering has exactly the same external signals.
        if let Some(word) = s.word_kernel.take() {
            let mut other = Self::from_words(word);
            if other.inputs == inputs
                && other.outputs == outputs
                && other.word_operations? < nodes.len()
            {
                other.packages = packages;
                return Some(other);
            }
        }
        Some(Self {
            body,
            inputs,
            outputs,
            packages,
            decisions: Some(nodes.len()),
            packed_state_bits: state.len(),
            packed_state_words: masks.len(),
            word_operations: None,
        })
    }
    pub(super) fn signals(&self) -> Vec<usize> {
        self.inputs.union(&self.outputs).copied().collect()
    }
    pub(super) fn is_output(&self, pin: usize) -> bool {
        self.outputs.contains(&pin)
    }
    pub(super) fn source(&self) -> &str {
        &self.body
    }
    pub(super) fn mapping(
        &self,
        pads: impl IntoIterator<Item = usize>,
    ) -> Option<BTreeMap<usize, usize>> {
        let signals = self.signals();
        let pins: BTreeMap<_, _> = signals.iter().copied().zip(pads).collect();
        (pins.len() == signals.len()).then_some(pins)
    }
    pub(super) fn exposed_on_board(pin: usize) -> bool {
        matches!(pin,0..=22|26..=28)
    }
    pub(super) fn board_mapping(&self) -> Option<BTreeMap<usize, usize>> {
        self.mapping((0..32).filter(|p| Self::exposed_on_board(*p)))
    }
    pub(super) fn configuration(&self, g: &FunctionGraph, d: &Value) -> Option<Value> {
        let pins = self.mapping(0..usize::try_from(d["max_gpio"].as_u64()?).ok()?.min(32))?;
        Some(
            json!({"devices":{d["part"].as_str()?:1},"implementation":"CPU sampled transfer with PWM wrap polling",
            "status":"PARTIAL MATCH","unassigned":[], "assignments":[{"peripheral":"PWM slice 0, free running; core 0; SIO","functions":g.features.keys().collect::<Vec<_>>(),
            "cpu_core":d["resource"]["cpu_core"],"scope":"Every driven output and its transitive state, including unnamed logic","input_bits":self.inputs,"output_bits":self.outputs,
            "package_gpio_scope":d["package_gpio_scope"],"gpio_bio_to_package":pins,"gpio_bio_to_pico":self.board_mapping(),"boolean_decisions":self.decisions,"word_operations":self.word_operations,"cpu_calls_per_sample":1}],
            "logic":"Complete initialized sampled digital cone; software WCET and sampling phase unverified.",
            "timing":{"clk_sys_hz":d["resource"]["pll_clock_hz"],"frequency_hz":"clk_sys / (DIV * counts), integer DIV 1..255, counts 2..65536",
            "service_condition":"Poll, sample, publish and compute once before the next wrap. Raw wrap flags coalesce. IRQ, flash and bus stalls affect latency.","wcet_sys_ticks":null,"verified_operating_range_hz":null},
            "qualification":"NOT_TESTED"}),
        )
    }
    pub(super) fn wire_groups(
        pins: &BTreeMap<usize, usize>,
        bits: &BTreeSet<usize>,
        to_board: bool,
    ) -> BTreeMap<isize, u32> {
        let mut masks = BTreeMap::<isize, u32>::new();
        for &b in bits {
            let p = pins[&b];
            let (src, dst) = if to_board { (b, p) } else { (p, b) };
            *masks.entry(dst as isize - src as isize).or_default() |= 1u32 << src;
        }
        masks
    }
    fn wiring(
        pins: &BTreeMap<usize, usize>,
        bits: &BTreeSet<usize>,
        name: &str,
        to_board: bool,
    ) -> String {
        Self::wire_groups(pins, bits, to_board)
            .into_iter()
            .map(|(shift, mask)| {
                let field = format!("({name} & 0x{mask:08x}u)");
                match shift.cmp(&0) {
                    std::cmp::Ordering::Less => format!("({field} >> {})", -shift),
                    std::cmp::Ordering::Greater => format!("({field} << {shift})"),
                    std::cmp::Ordering::Equal => field,
                }
            })
            .chain(std::iter::once("0u".into()))
            .collect::<Vec<_>>()
            .join(" | ")
    }
    pub(super) fn service_wiring(
        &self,
        pins: &BTreeMap<usize, usize>,
        hz: u64,
        counts: u64,
    ) -> Result<String> {
        let mask = |bits: &BTreeSet<usize>| bits.iter().fold(0u32, |m, b| m | (1 << pins[b]));
        Ok(format!(
            "#define INPUT_MASK {}u\n#define OUTPUT_MASK {}u\n#define SERVICE_HZ {hz}u\n#define SAMPLE_COUNTS {counts}u\nstatic inline uint32_t input_wires(uint32_t pads) {{ return {}; }}\nstatic inline uint32_t output_wires(uint32_t result) {{ return {}; }}\n",
            mask(&self.inputs),
            mask(&self.outputs),
            Self::wiring(pins, &self.inputs, "pads", false),
            Self::wiring(pins, &self.outputs, "result", true)
        ))
    }
    pub(super) fn write(&self, dir: &Path, setup: &Value) -> Result<String> {
        self.write_partition(dir, setup, "", "")
    }
    pub(super) fn write_partition(
        &self,
        dir: &Path,
        setup: &Value,
        preamble: &str,
        init: &str,
    ) -> Result<String> {
        use sha2::{Digest, Sha256};
        let pins: BTreeMap<usize, usize> =
            serde_json::from_value(setup["assignments"][0]["gpio_bio_to_package"].clone())?;
        let mask = |bits: &BTreeSet<usize>| bits.iter().fold(0u32, |m, b| m | (1 << pins[b]));
        let mut code = format!("#include <stdint.h>\n{preamble}{}", self.body);
        writeln!(
            code,
            "#ifndef BIO_HOST_TEST\n#include \"pico/stdlib.h\"\n#include \"hardware/pwm.h\"\n#include \"hardware/clocks.h\"\nstatic void publish(void) {{\n    uint32_t result = bio_output();\n    gpio_put_masked({}u, {});\n}}",
            mask(&self.outputs),
            Self::wiring(&pins, &self.outputs, "result", true)
        )?;
        writeln!(
            code,
            "bool start_bio_sampled(uint divider,uint counts) {{\n    if (clock_get_hz(clk_sys) != {}u || !divider || divider>255 || counts<2 || counts>65536) return false;\n{init}    gpio_init_mask({}u);\n    publish();\n    gpio_set_dir_out_masked({}u);",
            setup["timing"]["clk_sys_hz"],
            mask(&self.inputs) | mask(&self.outputs),
            mask(&self.outputs)
        )?;
        writeln!(
            code,
            "    pwm_config cfg=pwm_get_default_config();\n    pwm_config_set_clkdiv_int(&cfg, divider);\n    pwm_config_set_wrap(&cfg, counts-1);\n    pwm_init(0, &cfg, false);\n    pwm_clear_irq(0);\n    pwm_set_enabled(0,true);\n    for (;;) {{\n        while (!(pwm_hw->intr & 1u)) tight_loop_contents();\n        pwm_clear_irq(0);\n        uint32_t pads=gpio_get_all();\n        publish();\n        bio_step({});\n    }}\n}}\n#endif",
            Self::wiring(&pins, &self.inputs, "pads", false)
        )?;
        let name = format!("sample-{:x}.c", Sha256::digest(code.as_bytes()));
        fs::write(dir.join(&name), code)?;
        Ok(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn retained_cone_omits_unobserved_input_pads() {
        let dis = disassembly::parse(include_str!("../../tests/spec/parallel.dis")).unwrap();
        let mut sample = crate::word_updates::gpio::functions::inspect(&dis).unwrap();
        let k = Kernel::extract(&mut sample).unwrap();
        assert_eq!(k.inputs, BTreeSet::from([0, 1]));
        assert_eq!(k.outputs.len(), 9);
        let pins = k.board_mapping().unwrap();
        assert_eq!(pins.len(), 11);
        assert_eq!(pins.values().collect::<BTreeSet<_>>().len(), 11);
        let mut wide = k;
        wide.inputs = (0..29).collect();
        wide.outputs = BTreeSet::from([29]);
        assert!(wide.mapping(0..30).is_some());
        assert!(wide.board_mapping().is_none());
        assert!(wide.mapping(0..8).is_none());
    }
}
