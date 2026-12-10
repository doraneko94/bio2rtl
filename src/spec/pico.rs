//! Emit a bring-up function from a placed schedule. The caller owns the
//! listed pins, PWM slice, PIO blocks and system clock exclusively.
use super::*;
use sha2::{Digest, Sha256};
use std::fmt::Write as _;

pub(super) fn filename(program: &str) -> String {
    format!("pio-{:x}.pio", Sha256::digest(program.as_bytes()))
}
pub(super) fn write(dir: &Path, setup: &Value) -> Result<Option<String>> {
    if setup["implementation"] == "Synchronized hardware PWM slices" {
        return Ok(Some(write_pwm(dir, setup)?));
    }
    if setup["blocks"].is_null()
        || !setup["unassigned"].as_array().is_some_and(Vec::is_empty)
        || setup["status"] == "NO MATCH"
    {
        return Ok(None);
    }
    let rows = setup["assignments"]
        .as_array()
        .ok_or("missing placements")?;
    let mut headers = BTreeSet::new();
    let mut loaded = BTreeSet::new();
    let mut configure = String::new();
    let mut enable = String::new();
    for row in rows {
        let program = row["program"].as_str().ok_or("missing PIO source")?;
        headers.insert(filename(program));
        let symbol = program
            .lines()
            .next()
            .and_then(|s| s.strip_prefix(".program "))
            .ok_or("missing PIO symbol")?;
        let block = &row["block"];
        let sm = &row["sm"];
        let offset = &row["program_offset"];
        let entry = format!("{}:", row["entry_label"].as_str().unwrap());
        let pc = program
            .lines()
            .take_while(|s| *s != entry)
            .filter(|s| !s.starts_with('.') && !s.ends_with(':'))
            .count();
        let base = &row["out_base"];
        let count = &row["out_count"];
        if loaded.insert((block.to_string(), offset.to_string())) {
            writeln!(
                configure,
                "    if (pio_add_program_at_offset(pio{block}, &{symbol}_program, {offset}) < 0) return false;"
            )?;
        }
        writeln!(
            configure,
            "    {{\n        PIO p = pio{block};\n        const uint sm = {sm};\n        pio_sm_claim(p, sm);\n        pio_sm_config c = {symbol}_program_get_default_config({offset});\n        sm_config_set_clkdiv(&c, 1.0f);\n        sm_config_set_out_pins(&c, {base}, {count});"
        )?;
        if let Some(pin) = row["input_gpio"].as_u64() {
            writeln!(
                configure,
                "        gpio_init({pin});\n        gpio_set_input_enabled({pin}, true);\n        sm_config_set_jmp_pin(&c, {pin});"
            )?;
        }
        writeln!(
            configure,
            "        if (pio_sm_init(p, sm, {offset} + {pc}, &c) < 0) return false;\n        for (uint pin = {base}; pin < {base} + {count}; ++pin) pio_gpio_init(p, pin);\n        pio_sm_set_pins_with_mask(p, sm, 0, (uint32_t)(((1ull << {count}) - 1) << {base}));\n        pio_sm_set_consecutive_pindirs(p, sm, {base}, {count}, true);\n        pio_sm_put_blocking(p, sm, {}u);\n        pio_sm_exec(p, sm, pio_encode_pull(false, true));\n        pio_sm_exec(p, sm, pio_encode_mov(pio_y, pio_osr));\n        pio_sm_exec(p, sm, {});\n        pio_sm_exec(p, sm, pio_encode_mov(pio_isr, pio_null));\n    }}",
            row["initialize"]["OSR"],
            if row["initialize"]["X"] == row["initialize"]["Y"] {
                "pio_encode_mov(pio_x, pio_y)"
            } else {
                "pio_encode_mov_not(pio_x, pio_null)"
            }
        )?;
        writeln!(enable, "    pio_sm_set_enabled(pio{block}, {sm}, true);")?;
    }
    let mut source = String::from(
        "// Pico SDK 2.2.0. Run once after chip reset on exclusively owned hardware.\n#include \"pico/stdlib.h\"\n#include \"hardware/pio.h\"\n#include \"hardware/pwm.h\"\n#include \"hardware/clocks.h\"\n",
    );
    for h in headers {
        writeln!(source, "#include \"{h}.h\"")?;
    }
    let hz = &setup["timing"]["clk_sys_hz"];
    let max_counts = setup["timing"]["period_counts_range"][1]
        .as_u64()
        .ok_or("missing PWM period limit")?;
    writeln!(
        source,
        "\nbool start_bio_sampled(uint divider, uint counts) {{\n    if (clock_get_hz(clk_sys) != {hz}u || divider < 1 || divider > 255 || counts < 32 || counts > {max_counts}) return false;"
    )?;
    source.push_str("    gpio_init(0);\n    gpio_put(0, false);\n    gpio_set_dir(0, GPIO_OUT);\n    gpio_set_input_enabled(0, true);\n");
    source.push_str(&configure);
    source.push_str("    pwm_config cfg = pwm_get_default_config();\n    pwm_config_set_clkdiv_int(&cfg, divider);\n    pwm_config_set_wrap(&cfg, counts - 1);\n    pwm_init(0, &cfg, false);\n    pwm_set_chan_level(0, PWM_CHAN_A, counts / 2);\n    pwm_set_counter(0, counts / 2);\n    gpio_set_function(0, GPIO_FUNC_PWM);\n");
    let wave = &setup["periodic_output"];
    if let Some(pin) = wave["gpio"].as_u64() {
        let slice = wave["slice"].as_u64().ok_or("missing PWM slice")?;
        writeln!(
            source,
            "    pwm_config_set_wrap(&cfg, 2 * counts - 1);\n    pwm_init({slice}, &cfg, false);\n    pwm_set_chan_level({slice}, PWM_CHAN_A, counts);\n    pwm_set_counter({slice}, counts);\n    gpio_set_function({pin}, GPIO_FUNC_PWM);\n    pwm_set_counter(0, counts-1);"
        )?;
    }
    source.push_str(&enable);
    source.push_str("    busy_wait_us_32(2); // Workers reach WAIT with GP0 low.\n");
    if let Some(slice) = wave["slice"].as_u64() {
        writeln!(
            source,
            "    hw_set_bits(&pwm_hw->en, 1u | (1u << {slice}));"
        )?;
    } else {
        source.push_str("    pwm_set_enabled(0, true);\n");
    }
    source.push_str("    return true;\n}\n");
    Ok(Some(save_startup(dir, &source)?))
}

fn write_pwm(dir: &Path, setup: &Value) -> Result<String> {
    let t = &setup["timing"];
    let chosen = t["ticks_per_sample"]
        .as_u64()
        .ok_or("missing sample ticks")?;
    let mut src = String::from(
        "// Pico SDK 2.2.0, start once on exclusively owned slices and pins.\n#include \"pico/stdlib.h\"\n#include \"hardware/pwm.h\"\n#include \"hardware/clocks.h\"\n",
    );
    writeln!(
        src,
        "bool start_bio_sampled(uint divider, uint counts) {{\n    if (clock_get_hz(clk_sys) != {}u || divider != {}u || !counts || counts > {}u) return false;\n    pwm_config cfg = pwm_get_default_config();\n    pwm_config_set_clkdiv_int(&cfg, divider);",
        t["clk_sys_hz"], t["pwm_divider"], t["ticks_per_sample_range"][1]
    )?;
    let mut slices = BTreeSet::new();
    let mut mux = String::new();
    for row in setup["assignments"]
        .as_array()
        .ok_or("missing PWM assignments")?
    {
        let slice = row["timer"].as_u64().ok_or("missing slice")?;
        let gpio = row["pin"].as_u64().ok_or("missing PWM GPIO")?;
        let period = &row["period_samples"];
        let phase = row["counter_at_first_published_sample"]
            .as_u64()
            .ok_or("missing phase")?
            / chosen;
        if slices.insert(slice) {
            writeln!(
                src,
                "    pwm_config_set_wrap(&cfg, {period}u * counts - 1);\n    pwm_init({slice}, &cfg, false);\n    pwm_set_counter({slice}, {phase}u * counts);"
            )?;
        }
        writeln!(
            src,
            "    pwm_set_chan_level({slice}, {}, {}u * counts);",
            gpio % 2,
            row["high_samples"]
        )?;
        writeln!(mux, "    gpio_set_function({gpio}, GPIO_FUNC_PWM);")?;
    }
    src.push_str(&mux);
    let mask = slices.iter().fold(0u32, |mask, &s| mask | (1 << s));
    writeln!(
        src,
        "    hw_set_bits(&pwm_hw->en, {mask}u);\n    return true;\n}}"
    )?;
    save_startup(dir, &src)
}

fn save_startup(dir: &Path, source: &str) -> Result<String> {
    let file = format!("pico-{:x}.c", Sha256::digest(source.as_bytes()));
    fs::write(dir.join(&file), source)?;
    Ok(file)
}
