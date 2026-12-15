use super::*;
use crate::{project::Project, timing::Mode};

fn matching_config(dir: &Path, file: &Path, listing: &Path) -> Option<Project> {
    crate::project::validate_pair(listing, &dir.join(file)).ok()
}

fn code(h: &mut String, step: &str, commands: &str) -> Result<()> {
    write!(
        h,
        "<pre data-command='{}'>{}</pre>",
        esc(step),
        esc(commands)
    )?;
    Ok(())
}

fn shell_literal(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

pub(super) fn guide(h: &mut String, input: Option<&Path>, sampled: bool) -> Result<()> {
    let dir = input.and_then(Path::parent);
    let config = |file: &str| matching_config(dir?, Path::new(file), input?);
    let main = config("project.toml");
    let separate = config("timing.toml");
    let snapped = separate
        .as_ref()
        .or(main.as_ref())
        .filter(|p| p.mode == Mode::TimingEquivalent && p.timing.quantum_sampled);
    let q = snapped
        .and_then(|p| p.timing.quantum_divider_raw)
        .filter(|raw| raw & 0xffff == 0 && *raw >= 1 << 16)
        .map(|raw| raw >> 16);

    h.push_str("<p>Run these Bash commands from the bio2rtl source checkout. Install the Rust toolchain. Use the linked disassembly. Supply the host clock contract for timed deployment. Use a fresh output directory.</p>");
    let mut setup = String::new();
    if let (Some(dir), Some(file)) = (dir, input.and_then(Path::file_name)) {
        // Bundled examples use a portable repository-relative path.
        if dir
            .parent()
            .and_then(Path::file_name)
            .is_some_and(|p| p == "examples")
            && let Some(name) = dir.file_name()
        {
            writeln!(
                setup,
                "D={}",
                shell_literal(&Path::new("examples").join(name).to_string_lossy())
            )?;
        } else {
            setup.push_str(": \"${D:?Set D to the input project directory}\"\n");
        }
        writeln!(
            setup,
            "LISTING=$(realpath \"$D\"/{})",
            shell_literal(&file.to_string_lossy())
        )?;
    } else {
        setup.push_str(": \"${D:?Set D to the project directory}\" \"${LISTING:?Set LISTING to the linked disassembly}\"\n");
    }
    setup.push_str("mkdir -p build\nOUT=$(mktemp -d \"$PWD/build/bio2rtl.XXXXXX\")\ncargo build --locked --release --bin bio2rtl\nBIO2RTL=$(realpath \"${CARGO_TARGET_DIR:-target}/release/bio2rtl\")");
    code(h, "setup", &setup)?;
    if sampled {
        h.push_str("<h3>Sample-equivalent RTL</h3><p>For a listing-only project, the wrapper supplies clk, restart, sample_enable and sampled_gpio. Inspect pad_data and pad_oe after each enabled edge. This core has no fixed sample period. A discovered bio2rtl.toml selects its own contract. Use the timing procedure for a wrapper that expects timed RTL.</p>");
        code(
            h,
            "sample",
            r#""$BIO2RTL" deploy "$LISTING" -o "$OUT/sample""#,
        )?;
    }
    if main.as_ref().is_some_and(|p| p.ports.is_some()) {
        h.push_str("<h3>FPGA circuit with named ports</h3><p>Use the generated core.sv as the only HDL source. The project sets the sampling clock and external ports. Supply the board pin constraints for place and route.</p>");
        code(
            h,
            "fpga",
            r#""$BIO2RTL" deploy "$LISTING" -c "$D/project.toml" -o "$OUT/fpga""#,
        )?;
    }
    h.push_str("<h3>TR-1um mapping</h3><p>Install the mapping toolchain described in <code>docs/SETUP_en.md</code>. The mapped build emits structural Verilog, SPICE and evidence for subsequent checks.</p>");
    let project = if main.is_some() {
        "PROJECT=\"$D/project.toml\""
    } else {
        ": \"${PROJECT:?Set PROJECT to the matching project TOML}\""
    };
    code(
        h,
        "mapped",
        &format!(
            "{project}\n\"$BIO2RTL\" build \"$LISTING\" -c \"$PROJECT\" --build-dir \"$OUT/mapped\""
        ),
    )?;
    if main.is_some() && q.is_none() {
        h.push_str("<h3>Timing-equivalent RTL</h3><p>The integer-Quantum proof recipe requires a matching timing-equivalent snapped-GPIO project and an integral divider. For other clock contracts, consult <code>docs/CLI.md</code> and the project timing requirements.</p>");
        return Ok(());
    }
    h.push_str("<h3>Timing-equivalent RTL for Quantum-sampled GPIO</h3><p>This recipe requires a supported core-zero snapped GPIO project in timing-equivalent mode with an integer Quantum divider. Use the same machine image, divider, reference clock, synchronization and host restart conditions for mapping, proof and deployment. Install native Yosys with SAT and ABC, Verilator and a C++ build toolchain. Obtain the official bio-sim checkout specified in the repository README. Set BIO_SIM to its absolute path. Other timing contracts have separate procedures in <code>docs/CLI.md</code>.</p>");
    let period = q.map_or_else(
        || ": \"${Q:?Set Q to the matching integer Quantum period in reference clocks}\"".into(),
        |q| format!("Q={q}"),
    );
    let timed_project = if separate.is_some() {
        "PROJECT=\"$D/timing.toml\"\n\"$BIO2RTL\" build \"$LISTING\" -c \"$PROJECT\" --build-dir \"$OUT/timing-mapped\"\nTIMING_MAPPED=\"$OUT/timing-mapped\""
    } else {
        "TIMING_MAPPED=\"$OUT/mapped\""
    };
    code(
        h,
        "timed",
        &format!(
            r#"{period}
{timed_project}
: "${{BIO_SIM:?Set BIO_SIM to the official bio-sim checkout}}"
export BIO2RTL_PROOF_YOSYS=$(realpath "$(command -v yosys)")
cargo build --locked --release --example prove-counter-projection \
  --example check-retirement-control --example check-gpio-composition
"$(dirname "$BIO2RTL")/examples/prove-counter-projection" "$BIO_SIM" "$OUT/projection" \
  --yosys "$BIO2RTL_PROOF_YOSYS"
bash tests/timing/prepare_snapped.sh "$LISTING" "$TIMING_MAPPED" "$Q" \
  "$BIO_SIM" "$OUT/projection" "$BIO2RTL" "$OUT/evidence"
"$BIO2RTL" deploy "$LISTING" -c "$PROJECT" \
  --timing-evidence "$OUT/evidence" --formal-yosys "$BIO2RTL_PROOF_YOSYS" -o "$OUT/timed""#
        ),
    )?;
    h.push_str("<p>Inspect <code>core.sv</code> and the proof levels in <code>report.json</code> in the deploy output. Timing acceptance requires matching evidence. FPGA synthesis, routing, bitstream generation and board validation are separate steps. This report runs none of these commands.</p>");
    Ok(())
}
