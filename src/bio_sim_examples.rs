//! Build the bundled C sources with the external Baochip toolchain, then run the native CLI.
use crate::{
    build_cli::{TempDir, engine_root, unpack_assets},
    project::absolute,
};
use clap::Parser;
use std::{
    env,
    ffi::{OsStr, OsString},
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

const EXAMPLES: [&str; 5] = [
    "set_after_3_rises",
    "clock_divider_by4_75pct",
    "serial_pattern_1101",
    "clock_divider_by4",
    "i2c_gpio_2bit",
];

#[derive(Parser)]
#[command(about = "Build the bundled C examples using a baochip/bio-sim checkout")]
struct Args {
    bio_sim: PathBuf,
    #[arg(default_value="set_after_3_rises", value_parser = EXAMPLES)]
    example: String,
    /// Build each bundled example.
    #[arg(long)]
    all: bool,
    /// Copy the C sources without starting the external toolchain.
    #[arg(long)]
    prepare_only: bool,
}

fn run_command(cmd: &mut Command) -> Result<(), String> {
    print!("+ {}", cmd.get_program().to_string_lossy());
    for arg in cmd.get_args() {
        print!(" {}", arg.to_string_lossy());
    }
    println!();
    let result = cmd
        .status()
        .map_err(|e| format!("{}: {e}", cmd.get_program().to_string_lossy()))?;
    if result.success() {
        Ok(())
    } else {
        Err(format!(
            "{} exited with {result}",
            cmd.get_program().to_string_lossy()
        ))
    }
}

fn disassembly(dir: &Path, module: &str) -> Result<PathBuf, String> {
    let expected = dir.join(format!("{module}.dis"));
    if expected.is_file() {
        return Ok(expected);
    }
    let mut found = None;
    for entry in fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.extension() == Some(OsStr::new("dis"))
            && path.is_file()
            && found.replace(path).is_some()
        {
            return Err(format!("multiple .dis files under {}", dir.display()));
        }
    }
    found.ok_or_else(|| {
        format!(
            "bio-sim build completed but .dis was not found under {}",
            dir.display()
        )
    })
}

pub(crate) fn run(args: &[OsString]) -> Result<String, String> {
    let args = Args::parse_from(args);
    let checkout = absolute(&args.bio_sim)?;
    let sw = checkout.join("sw");
    if !sw.join("build.zig").is_file() {
        return Err(format!("not a bio-sim checkout: {}", checkout.display()));
    }
    if !args.prepare_only {
        if cfg!(windows) {
            eprintln!(
                "NOTE: the documented demo environment is the ubuntu2204_ishi-kai_EDA WSL distribution."
            );
        }
        if let Ok(distro) = env::var("WSL_DISTRO_NAME")
            && distro != "ubuntu2204_ishi-kai_EDA"
        {
            eprintln!(
                "NOTE: WSL distribution is {distro:?}; the documented standard is 'ubuntu2204_ishi-kai_EDA'."
            );
        }
        if !["riscv64-linux-gnu-objdump", "riscv64-unknown-elf-objdump"]
            .iter()
            .any(|cmd| {
                Command::new(cmd)
                    .arg("--version")
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()
                    .is_ok_and(|s| s.success())
            })
        {
            return Err("RISC-V objdump was not found. Install binutils-riscv64-linux-gnu.".into());
        }
    }
    let root = engine_root().unwrap_or(env::current_dir().map_err(|e| e.to_string())?);
    let temp;
    let inputs = if root.join("examples").is_dir() && root.join("technology").is_dir() {
        &root
    } else {
        temp = TempDir::new(&env::temp_dir())?;
        unpack_assets("examples", &temp.path)?;
        &temp.path
    };
    let native = env::current_exe().map_err(|e| e.to_string())?;
    let python = env::var_os("BIO2RTL_ZIG_PYTHON")
        .unwrap_or_else(|| if cfg!(windows) { "python" } else { "python3" }.into());
    let single = [args.example.as_str()];
    let examples = if args.all {
        EXAMPLES.as_slice()
    } else {
        &single
    };
    for &name in examples {
        println!("\n== {name} ==");
        let module = if name == "i2c_gpio_2bit" {
            "i2c-gpio-hw"
        } else {
            name
        };
        let dir = sw.join(module);
        let project = inputs.join("examples").join(name);
        let source = project.join("bio_sim/main.c");
        let target = dir.join("main.c");
        fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let contents = fs::read(&source).map_err(|e| format!("{}: {e}", source.display()))?;
        // Keep the external compiler's incremental inputs fresh only when their contents change.
        if fs::read(&target).ok().as_ref() != Some(&contents) {
            fs::write(&target, &contents).map_err(|e| format!("{}: {e}", target.display()))?;
        }
        println!("source: {} -> {}", source.display(), target.display());
        if args.prepare_only {
            continue;
        }
        run_command(
            Command::new(&python)
                .current_dir(&sw)
                .args(["-m", "ziglang", "build"])
                .arg(format!("-Dmodule={module}")),
        )?;
        let dis = disassembly(&dir, module)?;
        let firmware = fs::read(dir.join(format!("{module}.bin"))).map_err(|e| e.to_string())?;
        let decoded = crate::disassembly::image_from_listing(&dis).map_err(|e| e.to_string())?;
        if decoded.bytes != firmware {
            return Err(format!(
                "linked BIO firmware does not match listing: {}",
                dis.display()
            ));
        }
        let cfg = project.join("bio2rtl.toml");
        let build = root.join("build/bio_sim_demo").join(name);
        for subcommand in ["check", "build"] {
            let mut cmd = Command::new(&native);
            cmd.current_dir(&root)
                .arg(subcommand)
                .arg(&dis)
                .arg("-c")
                .arg(&cfg);
            if subcommand == "build" {
                cmd.arg("--build-dir").arg(&build);
            }
            run_command(&mut cmd)?;
        }
        println!(
            "PASS: {name}\n  dis:   {}\n  build: {}",
            dis.display(),
            build.display()
        );
    }
    Ok(String::new())
}
