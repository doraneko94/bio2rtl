// Run the distributed Test::process implementation with the existing recorded GPIO HAL.
// Xous invokes process after removing the leading "test" verb.
include!("stimulus.rs");
extern crate self as bao1x_hal_service;
extern crate self as log;
extern crate self as xous;
use std::string::String;

macro_rules! cmd_api {
    (test) => {};
}
#[macro_export]
macro_rules! info { ($($arg:tt)*) => {{ let _ = format_args!($($arg)*); }}; }
#[macro_export]
macro_rules! warn { ($($arg:tt)*) => { info!($($arg)*); }; }

#[derive(Debug)]
pub struct Error;
pub struct PageBuf;
impl PageBuf {
    pub fn new() -> Self {
        Self
    }
    pub fn as_ptr(&self) -> *const u8 {
        std::ptr::null()
    }
    pub fn as_str(&self) -> &str {
        ""
    }
}
pub enum SysCall {
    PlatformSpecific(usize, *const u8, usize, usize, usize, usize, usize),
}
pub fn rsyscall(_: SysCall) -> Result<(), Error> {
    unreachable!()
}
pub mod udma {
    pub enum AdcSource {
        Temperature,
        Ext(AdcExtChannel),
    }
    pub enum AdcExtChannel {
        Adc0,
    }
    pub struct Adc;
    impl Adc {
        pub fn raw_to_temp_celsius(_: u32) -> f32 {
            unreachable!()
        }
        pub fn raw_to_voltage(_: u32) -> f32 {
            unreachable!()
        }
    }
}
pub struct Adc;
impl Adc {
    pub fn new() -> Self {
        Self
    }
    pub fn read_raw(&self, _: udma::AdcSource, _: Option<u8>) -> u32 {
        unreachable!()
    }
    pub unsafe fn enable_channel(&self, _: udma::AdcExtChannel) {
        unreachable!()
    }
}
struct Ticktimer;
impl Ticktimer {
    fn elapsed_ms(&self) -> u64 {
        unreachable!()
    }
}
struct CommonEnv {
    stimulus: console::Stimulus,
    echo: AtomicBool,
    ticktimer: Ticktimer,
}
trait ShellCmdApi<'a> {
    fn process(&mut self, args: String, env: &mut CommonEnv) -> Result<Option<String>, Error>;
}
#[path = "../../examples/dabao-console/replacement/apps-dabao/dabao-console/src/cmds/test.rs"]
mod console;

fn env() -> CommonEnv {
    CommonEnv {
        echo: AtomicBool::new(false),
        ticktimer: Ticktimer,
        stimulus: console::Stimulus::default(),
    }
}

fn run(env: &mut CommonEnv, args: &str) -> String {
    // The pinned Xous dispatcher constructs a temporary Test on every dispatch.
    console::Test {}.process(args.into(), env).unwrap().unwrap()
}

fn loaded(name: &str) -> Option<console::Demo> {
    let (image, pads): (&[u8], u32) = match name {
        "counter" => (
            include_bytes!("../../examples/counter_capture_8bit/program.bin"),
            0x0d8f_000e,
        ),
        "serialpdm" => (
            include_bytes!("../../examples/serial_pdm_8bit/program.bin"),
            0x0001_180e,
        ),
        _ => unreachable!(),
    };
    let mut crc = u32::MAX;
    for byte in image
        .iter()
        .copied()
        .chain(std::iter::repeat(0))
        .take(0xf00)
    {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb88320 & 0u32.wrapping_sub(crc & 1));
        }
    }
    assert!(console::Demo::from_load(!crc, pads ^ (1 << 1), 50_000).is_none());
    assert!(console::Demo::from_load(!crc, pads, 20_000).is_none());
    assert!(console::Demo::from_load(!crc ^ 1, pads, 50_000).is_none());
    console::Demo::from_load(!crc, pads, 50_000)
}

#[test]
fn help_whitespace_and_invalid_commands() {
    let _guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut env = env();
    for (name, usage, invalid, valid, response) in [
        (
            "counter",
            "test counter init | count <N> | capture | reset | close",
            &["count", "count x", "count -1", "reset x"][..],
            "  counter   count  1  ",
            "Counter signal sequence complete",
        ),
        (
            "serialpdm",
            "test serialpdm init | level <0..255> | reset | start | stop | close",
            &["level", "level x", "level -1", "level 256", "reset x"][..],
            "  serialpdm   level  42  ",
            "Latched 42",
        ),
    ] {
        assert_eq!(run(&mut env, name), usage);
        for args in ["", "unknown"] {
            let help = run(&mut env, args);
            for cmd in ["test counter init", "test serialpdm init", "freemem", usage] {
                assert!(help.contains(cmd), "{help}");
            }
        }
        env.stimulus.loaded = loaded(name);
        run(&mut env, &format!("{name} init"));
        let before = LOG.lock().unwrap().clone();
        for command in invalid {
            run(&mut env, &format!("{name} {command}"));
        }
        assert_eq!(before, *LOG.lock().unwrap());
        assert_eq!(run(&mut env, valid), response);
        assert!(LOG.lock().unwrap().len() > before.len());
        assert_eq!(run(&mut env, "echo"), "");
        assert!(env.echo.swap(false, Ordering::SeqCst));
        run(&mut env, &format!("{name} close"));
    }
}

#[test]
fn switching_requires_matching_load_and_successful_release() {
    let _guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut env = env();
    CLAIMS.lock().unwrap().clear();
    for (name, other, pins) in [
        (
            "counter",
            "serialpdm",
            &[(IoxPort::PB, 5), (IoxPort::PC, 12), (IoxPort::PB, 11)][..],
        ),
        (
            "serialpdm",
            "counter",
            &[
                (IoxPort::PB, 5),
                (IoxPort::PC, 12),
                (IoxPort::PB, 4),
                (IoxPort::PC, 10),
                (IoxPort::PC, 11),
            ][..],
        ),
    ] {
        for wrong in [None, loaded(other)] {
            env.stimulus.loaded = wrong;
            let count = CLAIMS.lock().unwrap().len();
            let writes = LOG.lock().unwrap().len();
            assert!(run(&mut env, &format!("{name} init")).contains("Load"));
            assert_eq!(CLAIMS.lock().unwrap().len(), count);
            assert_eq!(LOG.lock().unwrap().len(), writes);
        }
        env.stimulus.loaded = loaded(name);
        run(&mut env, &format!("{name} init"));
        assert!(OWN.load(Ordering::SeqCst));
        let claims = CLAIMS.lock().unwrap().len();
        let writes = LOG.lock().unwrap().len();
        for op in ["init", "close", "reset"] {
            assert!(run(&mut env, &format!("{other} {op}")).contains(&format!("{name} close")));
        }
        assert_eq!(CLAIMS.lock().unwrap().len(), claims);
        assert_eq!(LOG.lock().unwrap().len(), writes);
        for op in ["clear", "reload", "pin 1", "clk 50000", "pad", "AAAA"] {
            assert!(env.stimulus.loader_conflict(op).is_some());
        }
        assert!(env.stimulus.loader_conflict("rx 1").is_none());
        RELEASE_FAIL.store(true, Ordering::SeqCst);
        DIRECTIONS.lock().unwrap().clear();
        assert!(run(&mut env, &format!("{name} close")).contains("failed"));
        assert_eq!(
            *DIRECTIONS.lock().unwrap(),
            pins.iter().map(|&(p, b)| (p, b, false)).collect::<Vec<_>>()
        );
        assert!(run(&mut env, &format!("{other} init")).contains(&format!("{name} close")));
        assert!(env.stimulus.loader_conflict("reload").is_some());
        RELEASE_FAIL.store(false, Ordering::SeqCst);
        run(&mut env, &format!("{name} close"));
        assert!(!OWN.load(Ordering::SeqCst));
        assert!(env.stimulus.loader_conflict("reload").is_none());
    }
    assert_eq!(*CLAIMS.lock().unwrap(), [0x1000_0820, 0x1c00_0030]);
}

#[test]
fn failed_worker_keeps_exclusion_until_cleanup_and_shell_drop_releases_new_owner() {
    let _guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut env = env();
    env.stimulus.loaded = loaded("serialpdm");
    run(&mut env, "serialpdm init");
    CRASH.store(true, Ordering::SeqCst);
    RELEASE_FAIL.store(true, Ordering::SeqCst);
    assert!(run(&mut env, "serialpdm reset").contains("release failed"));
    assert!(run(&mut env, "counter init").contains("serialpdm close"));
    RELEASE_FAIL.store(false, Ordering::SeqCst);
    assert!(run(&mut env, "serialpdm close").contains("released"));
    env.stimulus.loaded = loaded("counter");
    run(&mut env, "counter init");
    assert!(OWN.load(Ordering::SeqCst));
    drop(env);
    assert!(!OWN.load(Ordering::SeqCst));
}
