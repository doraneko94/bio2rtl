extern crate self as bao1x_hal_service;
extern crate self as log;
extern crate self as xous;
use std::string::String;

macro_rules! cmd_api {
    (test) => {};
}
macro_rules! mock_info { ($($arg:tt)*) => {{ let _ = format_args!($($arg)*); }}; }
pub(crate) use mock_info as info;
pub(crate) use mock_info as warn;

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
trait ShellCmdApi<'a> {
    fn process(&mut self, args: String, env: &mut CommonEnv) -> Result<Option<String>, Error>;
}
