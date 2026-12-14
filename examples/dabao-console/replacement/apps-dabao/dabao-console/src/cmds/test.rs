#[path = "counter.rs"]
mod counter;
#[path = "serialpdm.rs"]
mod serialpdm;

use bao1x_api::dabao::{APP_BIO_CLK_INDEX, APP_BIO_CODE_INDICES, APP_BIO_CODE_VALID, APP_BIO_PINS_INDEX};
use keystore::Keystore;
use std::sync::Mutex;

use String;

use crate::{CommonEnv, ShellCmdApi};

#[derive(Clone, Copy)]
enum Demo {
    Counter,
    SerialPdm,
}

impl Demo {
    // Check the loader's persisted configuration before touching host pins. A
    // successful reload must still be confirmed by the operator.
    fn check_saved(self, env: &CommonEnv) -> Result<(), String> {
        let (crc, pins): (u32, &[u8]) = match self {
            Self::Counter => (0xb357_93c8, &[1, 2, 3, 16, 17, 18, 19, 23, 24, 26, 27]),
            Self::SerialPdm => (0x6ba8_00b6, &[1, 2, 3, 11, 12, 16]),
        };
        let store = Keystore::new(&env.xns);
        let read = |key| store.read_app_key(key).map_err(|e| format!("Cannot read BIO key {}: {:?}", key, e));
        let mut valid = [0; 32];
        valid[0] = 1;
        if read(APP_BIO_CODE_VALID)? != valid {
            return Err("Upload the complete BIO program first".into());
        }
        let mut expected_pins = [0; 32];
        expected_pins[..pins.len()].copy_from_slice(pins);
        if read(APP_BIO_PINS_INDEX)? != expected_pins
            || read(APP_BIO_CLK_INDEX)?[..4] != 50_000u32.to_le_bytes()
        {
            return Err("Upload with this demo's pads and 50 kHz Quantum first".into());
        }
        let mut digest = crc32fast::Hasher::new();
        for key in APP_BIO_CODE_INDICES {
            digest.update(&read(key)?);
        }
        if digest.finalize() != crc {
            return Err("Saved BIO program does not match this demo".into());
        }
        Ok(())
    }
}

// CmdEnv creates a fresh Test for each dispatch. The process owns the host
// grants until close succeeds, including across USB console reconnects.
struct Stimulus {
    counter: Option<counter::Host>,
    pdm: Option<serialpdm::Host>,
}

static STIMULUS: Mutex<Stimulus> = Mutex::new(Stimulus { counter: None, pdm: None });

fn stimulus(demo: Demo, args: &[&str], env: &CommonEnv) -> String {
    if args.is_empty() {
        return match demo {
            Demo::Counter => counter::USAGE,
            Demo::SerialPdm => serialpdm::USAGE,
        }
        .into();
    }
    let mut host = STIMULUS.lock().unwrap();
    match demo {
        Demo::Counter if host.pdm.is_some() => return "Run test serialpdm close first".into(),
        Demo::SerialPdm if host.counter.is_some() => return "Run test counter close first".into(),
        _ => (),
    }
    if args == ["init"] {
        if let Err(reason) = demo.check_saved(env) {
            return reason;
        }
    }
    match demo {
        Demo::Counter => counter::run(&mut host.counter, args),
        Demo::SerialPdm => serialpdm::run(&mut host.pdm, args),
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

        #[allow(unused_variables)]
        let helpstring = "test [proc] [freemem] [interrupts] [panic] [env]";

        let mut tokens = args.split_whitespace();

        if let Some(sub_cmd) = tokens.next() {
            match sub_cmd {
                "counter" => return Ok(Some(stimulus(Demo::Counter, &tokens.collect::<Vec<_>>(), _env))),
                "serialpdm" => return Ok(Some(stimulus(Demo::SerialPdm, &tokens.collect::<Vec<_>>(), _env))),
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
                    xous::rsyscall(xous::SysCall::PlatformSpecific(2, page_buf.as_ptr(), 0, 0, 0, 0, 0))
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
                    xous::rsyscall(xous::SysCall::PlatformSpecific(1, page_buf.as_ptr(), 0, 0, 0, 0, 0))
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
                    xous::rsyscall(xous::SysCall::PlatformSpecific(3, page_buf.as_ptr(), 0, 0, 0, 0, 0))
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
                        log::info!("raw: {} volts: {:.3}V", raw, bao1x_hal::udma::Adc::raw_to_voltage(raw));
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
