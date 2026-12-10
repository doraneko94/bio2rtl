//! Count physical operations by reusing the update forms already grouped for each register.
use super::{Behavior, Expr, Map, Register, Rule, Structure};
use crate::{edge_model::structure::Kind, event_relation::quoted_name, semantic_ssa::Report};
use serde::Serialize;
use serde_json::{Number, json};
use std::{cmp::Reverse, collections::BTreeSet, fmt::Write, path::Path};

impl Rule<'_> {
    /// The first string preserves the reference's tie-break on tuple representation.
    fn object_form(&self) -> (String, String) {
        let kind = self.kind();
        let (key, name) = match (self.pattern.kind, self.expression) {
            (Kind::LoadConst, Expr::Const { value }) => {
                (value.to_string(), format!("{kind}({value})"))
            }
            (Kind::StateCopy, Expr::State { state_family }) => {
                (quoted_name(state_family), format!("{kind}({state_family})"))
            }
            (Kind::UpCounter | Kind::DownCounter, _) => {
                return (format!("('{kind}',)"), kind.into());
            }
            (Kind::ShiftLeftInsert, Expr::Op { args, .. }) => {
                let amount = self
                    .pattern
                    .shift_amount
                    .as_ref()
                    .expect("classified shift amount");
                let insert = args[self
                    .pattern
                    .insert_operand
                    .expect("classified insert operand")]
                .python_key();
                (
                    format!("{amount}, {insert}"),
                    format!("{kind}(k={amount},insert={insert})"),
                )
            }
            _ => (self.key.clone(), format!("{kind}:{}", self.key)),
        };
        (format!("('{kind}', {key})"), name)
    }
}

#[derive(Serialize)]
struct Family<'a> {
    family: &'a str,
    width: &'a Number,
    hardware_kind: &'static str,
    effective_writes: usize,
    cfg_write_edges: usize,
    distinct_update_forms: usize,
    update_form_uses: indexmap::IndexMap<String, usize>,
    pattern_kinds: Map<&'static str, usize>,
    recurrence_uses: usize,
    recurrence_forms: usize,
    cfg_to_recurrence_ratio: Option<f64>,
    likely_object: &'static str,
}

impl<'a> Family<'a> {
    fn measure(reg: &'a Register, rules: &[Rule]) -> Self {
        let mut kinds = Map::new();
        let mut forms = Map::new();
        let mut edges = BTreeSet::new();
        let mut uses = 0;
        let mut recurrences = 0;
        let mut recurrence_forms = 0;
        for rule in rules {
            let count = rule.edges.len();
            uses += count;
            *kinds.entry(rule.kind()).or_insert(0) += count;
            edges.extend(rule.edges.iter().copied());
            let n = forms.entry(rule.object_form()).or_insert(0);
            if matches!(
                rule.pattern.kind,
                Kind::UpCounter | Kind::DownCounter | Kind::ShiftLeftInsert
            ) {
                recurrences += count;
                recurrence_forms += usize::from(*n == 0);
            }
            *n += count;
        }
        let likely = match reg.hardware_kind {
            "SHIFT_REGISTER" => "SHIFT_REGISTER",
            "UP_COUNTER" => "COUNTER_UP",
            "DOWN_COUNTER" => "COUNTER_DOWN",
            _ if kinds.contains_key("STATE_COPY") && kinds.contains_key("LOAD_CONST") => {
                "CONTROL_OR_DATA_REGISTER"
            }
            _ if kinds.contains_key("GENERIC_EXPR") && uses <= 4 => "SMALL_DATAPATH_REGISTER",
            _ if kinds.keys().all(|&k| k == "LOAD_CONST") => "FLAG_OR_ENUM_REGISTER",
            _ => "GENERAL_REGISTER",
        };
        // The map is already in tuple-key order. A stable sort keeps ties in that order.
        let mut ordered: Vec<_> = forms.into_iter().collect();
        ordered.sort_by_key(|(_, n)| Reverse(*n));
        Self {
            family: &reg.name,
            width: &reg.width,
            hardware_kind: reg.hardware_kind,
            effective_writes: uses,
            cfg_write_edges: edges.len(),
            distinct_update_forms: ordered.len(),
            update_form_uses: ordered
                .into_iter()
                .map(|((_, label), n)| (label, n))
                .collect(),
            pattern_kinds: kinds,
            recurrence_uses: recurrences,
            recurrence_forms,
            cfg_to_recurrence_ratio: (recurrence_forms > 0)
                .then(|| recurrences as f64 / recurrence_forms as f64),
            likely_object: likely,
        }
    }
    fn write(&self, text: &mut String) {
        writeln!(text,"{} [{} bit] -> {}\n  effective writes      : {}\n  CFG write edges       : {}\n  distinct update forms : {}\n  recurrence            : {} occurrence(s) / {} form(s)", self.family,self.width,self.likely_object,self.effective_writes,self.cfg_write_edges,self.distinct_update_forms,self.recurrence_uses,self.recurrence_forms).unwrap();
        if let Some(ratio) = self.cfg_to_recurrence_ratio {
            writeln!(text, "  recurrence duplication: {ratio:.2}x").unwrap();
        }
        let kinds = self
            .pattern_kinds
            .iter()
            .map(|(k, n)| format!("{k}={n}"))
            .collect::<Vec<_>>()
            .join(", ");
        writeln!(
            text,
            "  pattern kinds         : {}\n  update forms:",
            if kinds.is_empty() { "-" } else { &kinds }
        )
        .unwrap();
        for (name, n) in &self.update_form_uses {
            writeln!(text, "    {n:3}x {name}").unwrap();
        }
        text.push('\n');
    }
}
impl Behavior<'_> {
    pub(super) fn write_objects(
        &self,
        structure: &Structure,
        (blocks, edges): (usize, usize),
        path: &Path,
    ) -> Result<(), String> {
        let families: Vec<_> = self
            .registers
            .values()
            .map(|r| {
                Family::measure(
                    r,
                    self.rules
                        .get(r.name.as_str())
                        .map_or(&[][..], Vec::as_slice),
                )
            })
            .collect();
        let forms: usize = families.iter().map(|f| f.distinct_update_forms).sum();
        let occurrences: usize = families.iter().map(|f| f.recurrence_uses).sum();
        let recurrence_forms: usize = families.iter().map(|f| f.recurrence_forms).sum();
        let bits = structure.total_bits();
        let write_edges = structure.edge_writes.len();
        let mut text = format!(
            "CPU-PROGRAM -> HARDWARE OBJECT DIAGNOSTIC\n{}\nphysical state families       : {}\nphysical state bits           : {bits}\nsemantic CFG reach blocks     : {blocks}\nsemantic CFG reach edges      : {edges}\neffective state writes        : {}\neffective CFG write edges     : {write_edges}\ndistinct state update forms   : {forms}\nrecurrence occurrences        : {occurrences}\ndistinct recurrence forms     : {recurrence_forms}\n",
            "=".repeat(72),
            families.len(),
            self.writes
        );
        if recurrence_forms > 0 {
            writeln!(
                text,
                "recurrence occurrence/form   : {:.2}x",
                occurrences as f64 / recurrence_forms as f64
            )
            .unwrap();
        }
        writeln!(
            text,
            "\nPer-family inferred hardware objects\n{}",
            "-".repeat(72)
        )
        .unwrap();
        for f in &families {
            f.write(&mut text);
        }
        Report::from_parts(text,json!({"physical_families":families.len(),"physical_bits":bits,
            "semantic_reach_blocks":blocks,"semantic_reach_edges":edges,"effective_writes":self.writes,"effective_write_edges":write_edges,
            "distinct_update_forms":forms,"recurrence_uses":occurrences,"recurrence_forms":recurrence_forms,"families":families})).write(path)
    }
}
