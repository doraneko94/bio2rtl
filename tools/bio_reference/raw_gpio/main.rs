//! Check every consumer of the raw GPIO bus on the elaborated official design.
//! Changes made strictly between edges may affect D of the first synchronizer.
//! D is overwritten with the next external choice before the next sampling edge.
use roxmltree::{Document, Node};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{collections::HashSet, fs, time::Instant};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
type Element<'a> = Node<'a, 'a>;

fn children(n: Element<'_>) -> Vec<Element<'_>> {
    n.children().filter(Node::is_element).collect()
}
fn named(n: Element<'_>, tag: &str, name: &str) -> bool {
    n.has_tag_name(tag) && n.attribute("name") == Some(name)
}
fn wire(n: Element<'_>, name: &str) -> bool {
    named(n, "varref", name)
}
fn integer(n: Element<'_>) -> Option<u32> {
    let (_, value) = n.attribute("name")?.split_once("'h")?;
    n.has_tag_name("const")
        .then(|| u32::from_str_radix(value, 16).ok())?
}
fn bit(n: Element<'_>, name: &str) -> Option<u32> {
    match &children(n)[..] {
        [bus, index, width]
            if n.has_tag_name("sel") && wire(*bus, name) && integer(*width) == Some(1) =>
        {
            integer(*index)
        }
        _ => None,
    }
}
fn scope<'a>(n: Element<'a>) -> Option<&'a str> {
    n.ancestors()
        .find(|x| x.has_tag_name("scope"))?
        .attribute("name")
}
fn sampling_edge(n: Element<'_>) -> bool {
    let Some(proc) = n.parent().filter(|p| p.has_tag_name("always")) else {
        return false;
    };
    let sensitivity: Vec<_> = proc
        .children()
        .filter(|x| x.has_tag_name("sentree"))
        .collect();
    if let [tree] = &sensitivity[..]
        && let [event] = &children(*tree)[..]
        && let [clk] = &children(*event)[..]
    {
        return event.has_tag_name("senitem")
            && event.attribute("edgeType") == Some("POS")
            && wire(*clk, "aclk");
    }
    false
}
fn audit(source: &str) -> Result<serde_json::Value> {
    let doc = Document::parse(source)?;
    let nodes = doc.descendants();
    let mut visited = HashSet::new();
    let mut pins = Vec::new();
    let mut inputs = Vec::new();
    let mut top = 0;
    let mut samples = 0;
    let mut clock_wires = 0;
    let mut raw_refs = 0;
    for reference in nodes.filter(Node::is_element) {
        // Every behavioral reference is examined, even in another hierarchy
        // or on an unexpected left-hand side, sensitivity list or expression.
        let name = reference.attribute("name").unwrap_or("");
        if reference.has_tag_name("contassign")
            && scope(reference) == Some("bio_bdma_wrapper")
            && let [a, b] = &children(reference)[..]
            && wire(*a, "fclk")
            && wire(*b, "aclk")
        {
            clock_wires += 1;
        }
        if !matches!(name.rsplit('.').next(), Some("gpio_in" | "pi"))
            || matches!(reference.tag_name().name(), "var" | "varscope")
        {
            continue;
        }
        if !reference.has_tag_name("varref") {
            return Err(format!(
                "unexpected raw GPIO reference {} {name}",
                reference.tag_name().name()
            )
            .into());
        }
        raw_refs += 1;
        let stmt = reference
            .ancestors()
            .find(|x| matches!(x.tag_name().name(), "contassign" | "assigndly"))
            .ok_or("raw GPIO used outside a reviewed assignment")?;
        if !visited.insert(stmt.id()) {
            continue;
        }
        let [rhs, lhs] = &children(stmt)[..] else {
            return Err("malformed assignment".into());
        };
        let continuous = stmt.has_tag_name("contassign")
            && stmt.parent().is_some_and(|p| p.has_tag_name("scope"));
        match scope(stmt) {
            Some("TOP") if continuous && wire(*rhs, "gpio_in") && wire(*lhs, "gpio_in") => top += 1,
            Some("bio_bdma_wrapper") if continuous && wire(*lhs, "pi") => {
                pins.push(bit(*rhs, "gpio_in").ok_or("input pin is not a raw bus bit")?);
            }
            Some("bio_bdma_wrapper.bio_bdma") if continuous && rhs.has_tag_name("xor") => {
                let [pad, inv] = &children(*rhs)[..] else {
                    return Err("malformed polarity gate".into());
                };
                let i = bit(*lhs, "gpio_in").ok_or("extra combinational raw GPIO consumer")?;
                if !wire(*pad, "pi") || bit(*inv, "in_invert") != Some(i) {
                    return Err("incorrect polarity gate".into());
                }
                inputs.push(i);
            }
            Some("bio_bdma_wrapper.bio_bdma")
                if stmt.has_tag_name("assigndly")
                    && wire(*rhs, "gpio_in")
                    && wire(*lhs, "gpio_in_sync0")
                    && sampling_edge(stmt) =>
            {
                samples += 1
            }
            _ => {
                return Err(format!(
                    "raw GPIO has an unexpected consumer at {:?}",
                    stmt.attribute("loc")
                )
                .into());
            }
        }
    }
    pins.sort_unstable();
    inputs.sort_unstable();
    let bits: Vec<_> = (0..32).collect();
    if pins != bits || inputs != bits || (top, samples, clock_wires, raw_refs) != (1, 1, 1, 131) {
        return Err(format!("incomplete raw GPIO path: TOP {top}, pins {}, polarity {}, samplers {samples}, clock links {clock_wires}, refs {raw_refs}",pins.len(),inputs.len()).into());
    }
    Ok(
        json!({"raw_signal_references":raw_refs,"wrapper_input_bits":pins.len(),"polarity_bits":inputs.len(),"only_sequential_sink":"gpio_in_sync0[31:0] on posedge aclk, connected to fclk","additional_combinational_or_sequential_consumers":0}),
    )
}
fn main() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let input = args
        .next()
        .ok_or("expected elaborated XML and output JSON")?;
    let output = args.next().ok_or("missing output JSON")?;
    if args.next().is_some() {
        return Err("too many arguments".into());
    }
    fs::write(&output, "{\"status\":\"INCOMPLETE\"}\n")?;
    let start = Instant::now();
    let xml = fs::read_to_string(&input)?;
    let digest = format!("{:x}", Sha256::digest(xml.as_bytes()));
    let proof = match audit(&xml) {
        Ok(proof) => proof,
        Err(error) => {
            let result = json!({"status":"FAIL","obligation":"Raw GPIO fanout must end only at the rising-edge first synchronizer.","reason":error.to_string(),"xml_sha256":digest});
            fs::write(&output, serde_json::to_string_pretty(&result)? + "\n")?;
            return Err(error);
        }
    };
    let result = json!({"status":"PASS","method":"Structural inspection of the entire unoptimized Verilator XML design for the raw GPIO fanout.","netlist":proof,"xml_sha256":digest,"seconds":start.elapsed().as_secs_f64(),"scope":"Raw pad changes with clocks held fixed, after sampling and before the next external choice. Existing storage and driven pads are independent of this temporary value. Sampling at an active edge, analog effects, host and stopped-core projections are separate obligations."});
    fs::write(output, serde_json::to_string_pretty(&result)? + "\n")?;
    println!("{result}");
    Ok(())
}
