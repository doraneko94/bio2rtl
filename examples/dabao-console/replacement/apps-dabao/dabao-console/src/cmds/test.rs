#[path = "counter.rs"]
mod counter;
#[path = "serialpdm.rs"]
mod serialpdm;
use String;

use crate::{CommonEnv, ShellCmdApi};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Demo {
    Counter,
    SerialPdm,
}

impl Demo {
    // crc32fast over the complete zero-padded 0xf00-byte bio-loader image.
    // Identifies the shipped demos for accidental image/pad mix-ups.
    pub(super) fn from_load(crc: u32, pads: u32, quantum_hz: u32) -> Option<Self> {
        match (crc, pads, quantum_hz) {
            (0xb357_93c8, 0x0d8f_000e, 50_000) => Some(Self::Counter),
            (0x6ba8_00b6, 0x0001_180e, 50_000) => Some(Self::SerialPdm),
            _ => None,
        }
    }
    fn name(self) -> &'static str {
        match self {
            Self::Counter => "counter",
            Self::SerialPdm => "serialpdm",
        }
    }
}

// The upstream dispatcher creates a fresh Test for each command. CommonEnv
// keeps this session alive across commands and releases it on shell shutdown.
#[derive(Default)]
pub(super) struct Stimulus {
    pub(super) loaded: Option<Demo>,
    counter: Option<counter::Host>,
    pdm: Option<serialpdm::Host>,
}

impl Stimulus {
    pub(super) fn owner(&self) -> Option<Demo> {
        if self.counter.is_some() {
            Some(Demo::Counter)
        } else if self.pdm.is_some() {
            Some(Demo::SerialPdm)
        } else {
            None
        }
    }

    pub(super) fn loader_conflict(&self, args: &str) -> Option<String> {
        // bio ready and the echo commands are handled before this check.
        if args.starts_with("rx") || args.starts_with("tx") {
            return None;
        }
        self.owner()
            .map(|d| format!("ERR run test {} close before changing the BIO", d.name()))
    }

    fn run(&mut self, demo: Demo, args: &[&str]) -> String {
        if let Some(other) = self.owner().filter(|d| *d != demo && !args.is_empty()) {
            return format!("Run test {} close first", other.name());
        }
        if args == ["init"] && self.loaded != Some(demo) {
            return format!(
                "Load the {} BIO with its documented pads and 50 kHz Quantum first",
                demo.name()
            );
        }
        match demo {
            Demo::Counter => counter::run(&mut self.counter, args),
            Demo::SerialPdm => serialpdm::run(&mut self.pdm, args),
        }
    }
}

impl Drop for Stimulus {
    fn drop(&mut self) {
        if let Err(e) = counter::close(&mut self.counter) {
            log::warn!("{}", e);
        }
        if let Err(e) = serialpdm::close(&mut self.pdm) {
            log::warn!("{}", e);
        }
    }
}

#[derive(Debug)]
pub struct Test {}

impl<'a> ShellCmdApi<'a> for Test {
    cmd_api!(test);

    // inserts boilerplate for command API

    fn process(&mut self, args: String, _env: &mut CommonEnv) -> Result<Option<String>, xous::Error> {
        use core::fmt::Write;
        let mut ret = String::new();

        let helpstring = "test [proc] [freemem] [interrupts] [panic] [env]";

        let mut tokens = args.split_whitespace();

        if let Some(sub_cmd) = tokens.next() {
            match sub_cmd {
                "counter" | "serialpdm" => {
                    let demo = if sub_cmd == "counter" {
                        Demo::Counter
                    } else {
                        Demo::SerialPdm
                    };
                    return Ok(Some(_env.stimulus.run(demo, &tokens.collect::<Vec<_>>())));
                }
                "timer" => {
                    let start = _env.ticktimer.elapsed_ms();
                    log::info!("Timer test - runs forever");
                    let mut seconds = 0;
                    loop {
                        let elapsed = _env.ticktimer.elapsed_ms() - start;
                        if elapsed > seconds * 1000 {
                            log::info!("{} s", seconds);
                            seconds += 1;
                        }
                    }
                }
                "echo" => {
                    _env.echo.store(true, std::sync::atomic::Ordering::SeqCst);
                }
                "panic" => {
                    log::info!("System will panic now");
                    panic!("test panic");
                }
                "proc" => {
                    // hard coded - debug feature - if the platform ABI changes its name or opcode map this
                    // can break, but also this routine is not meant for public
                    // consumption and coding it here avoids breaking dependencies to the Xous API crate.
                    let page_buf = xous::PageBuf::new();
                    xous::rsyscall(xous::SysCall::PlatformSpecific(
                        2,
                        page_buf.as_ptr(),
                        0,
                        0,
                        0,
                        0,
                        0,
                    ))
                    .unwrap();

                    log::info!("Process listing:");
                    for line in page_buf.as_str().lines() {
                        log::info!("{}", line);
                    }
                }
                "freemem" => {
                    // hard coded - debug feature - if the platform ABI changes its name or opcode map this
                    // can break, but also this routine is not meant for public
                    // consumption and coding it here avoids breaking dependencies to the Xous API crate.
                    let page_buf = xous::PageBuf::new();
                    xous::rsyscall(xous::SysCall::PlatformSpecific(
                        1,
                        page_buf.as_ptr(),
                        0,
                        0,
                        0,
                        0,
                        0,
                    ))
                    .unwrap();

                    log::info!("RAM usage:");
                    for line in page_buf.as_str().lines() {
                        log::info!("{}", line);
                    }
                }
                "interrupts" => {
                    // hard coded - debug feature - if the platform ABI changes its name or opcode map this
                    // can break, but also this routine is not meant for public
                    // consumption and coding it here avoids breaking dependencies to the Xous API crate.
                    let page_buf = xous::PageBuf::new();
                    xous::rsyscall(xous::SysCall::PlatformSpecific(
                        3,
                        page_buf.as_ptr(),
                        0,
                        0,
                        0,
                        0,
                        0,
                    ))
                    .unwrap();

                    log::info!("Interrupt handlers:");
                    for line in page_buf.as_str().lines() {
                        log::info!("{}", line);
                    }
                }
                #[cfg(feature = "bio-math-test")]
                "cos" => {
                    let mut math = bio_lib::c::math_test::MathTest::new().unwrap();
                    math.test_cos();
                }
                #[cfg(feature = "bio-wheel-test")]
                "wheel" => {
                    let mut wheel =
                        bio_lib::c::colorwheel::Colorwheel::new(arbitrary_int::u5::from_u8(5), 12, 2, None)
                            .unwrap();
                    // run forever, code blocks here
                    wheel.run(None);
                }
                "temp" => {
                    let adc = bao1x_hal_service::Adc::new();
                    let raw_temp = adc.read_raw(bao1x_hal::udma::AdcSource::Temperature, Some(8));
                    log::info!(
                        "raw: {}, temp: {}",
                        raw_temp,
                        bao1x_hal::udma::Adc::raw_to_temp_celsius(raw_temp)
                    );
                }
                "adc" => {
                    let adc = bao1x_hal_service::Adc::new();
                    // safety - we have manually checked there are no conflicts with this mapping
                    unsafe { adc.enable_channel(bao1x_hal::udma::AdcExtChannel::Adc0) };
                    loop {
                        let raw = adc.read_raw(
                            bao1x_hal::udma::AdcSource::Ext(bao1x_hal::udma::AdcExtChannel::Adc0),
                            Some(8),
                        );
                        log::info!(
                            "raw: {} volts: {:.3}V",
                            raw,
                            bao1x_hal::udma::Adc::raw_to_voltage(raw)
                        );
                        std::thread::sleep(std::time::Duration::from_millis(500));
                    }
                }
                "env" => {
                    log::info!("{:?}", std::env::vars());
                }
                _ => {
                    write!(ret, "{}\n{}\n{}", helpstring, counter::USAGE, serialpdm::USAGE).unwrap();
                }
            }
        } else {
            write!(ret, "{}\n{}\n{}", helpstring, counter::USAGE, serialpdm::USAGE).unwrap();
        }
        Ok(Some(ret))
    }
}
