// Run the distributed Test::process implementations with the existing recorded GPIO HAL.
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
    echo: AtomicBool,
    ticktimer: Ticktimer,
}
trait ShellCmdApi<'a> {
    fn process(&mut self, args: String, env: &mut CommonEnv) -> Result<Option<String>, Error>;
}
#[path = "../../examples/counter_capture_8bit/dabao-console/replacement/apps-dabao/dabao-console/src/cmds/test.rs"]
mod counter_console;
#[path = "../../examples/serial_pdm_8bit/dabao-console/replacement/apps-dabao/dabao-console/src/cmds/test.rs"]
mod pdm_console;

#[test]
fn help_whitespace_and_invalid_commands() {
    let _guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut env = CommonEnv {
        echo: AtomicBool::new(false),
        ticktimer: Ticktimer,
    };
    let mut counter = counter_console::Test {};
    let mut pdm = pdm_console::Test {};
    for (test, name, other, usage, invalid, valid, response) in [
        (
            &mut counter as &mut dyn ShellCmdApi,
            "counter",
            "serialpdm",
            "test counter init | count <N> | capture | reset | close",
            &["count", "count x", "count -1", "reset x"][..],
            "  counter   count  1  ",
            "Counter signal sequence complete",
        ),
        (
            &mut pdm as &mut dyn ShellCmdApi,
            "serialpdm",
            "counter",
            "test serialpdm init | level <0..255> | reset | start | stop | close",
            &["level", "level x", "level -1", "level 256", "reset x"][..],
            "  serialpdm   level  42  ",
            "Latched 42",
        ),
    ] {
        let mut run = |args: &str| test.process(args.into(), &mut env).unwrap().unwrap();
        assert_eq!(run(name), usage);
        for args in ["", "unknown", other] {
            let help = run(args);
            assert!(help.contains(usage) && help.contains("freemem"), "{help}");
            assert!(!help.contains(&format!("test {other}")));
        }
        run(&format!("{name} init"));
        let before = LOG.lock().unwrap().clone();
        for command in invalid {
            run(&format!("{name} {command}"));
        }
        assert_eq!(before, *LOG.lock().unwrap());
        assert_eq!(run(valid), response);
        assert!(LOG.lock().unwrap().len() > before.len());
        assert_eq!(run("echo"), "");
        assert!(env.echo.swap(false, Ordering::SeqCst));
        test.process(format!("{name} close"), &mut env).unwrap();
    }
}
