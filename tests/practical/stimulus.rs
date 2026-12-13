// Execute the distributed worker and parser with recorded HAL calls, without owning real GPIO.
extern crate self as bao1x_api;
extern crate self as bao1x_hal;
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
    time::{Duration, Instant},
};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IoxPort {
    PB,
    PC,
}
pub enum IoxDir {
    Input,
    Output,
}
pub enum IoxFunction {
    Gpio,
}
pub enum IoxValue {
    High,
    Low,
}
pub struct IoxHal;
pub trait IoSetup {}
impl IoSetup for IoxHal {}
static LOG: Mutex<Vec<(IoxPort, u8, bool)>> = Mutex::new(Vec::new());
static RELEASE_FAIL: AtomicBool = AtomicBool::new(false);
static CRASH: AtomicBool = AtomicBool::new(false);
static OWN: AtomicBool = AtomicBool::new(false);
impl IoxHal {
    pub fn new() -> Self {
        Self
    }
    pub fn set_gpio_pin_value(&self, p: IoxPort, b: u8, v: IoxValue) {
        assert!(OWN.load(Ordering::SeqCst));
        if CRASH.swap(false, Ordering::SeqCst) {
            panic!("mock worker stopped");
        }
        LOG.lock()
            .unwrap()
            .push((p, b, matches!(v, IoxValue::High)));
    }
    pub fn setup_pin(
        &self,
        _: IoxPort,
        _: u8,
        _: Option<IoxDir>,
        _: Option<IoxFunction>,
        _: Option<()>,
        _: Option<()>,
        _: Option<()>,
        _: Option<()>,
    ) {
    }
}
pub mod bio_resources {
    pub struct ResourceSpec(pub u32);
    impl ResourceSpec {
        pub fn new(_: &str) -> Self {
            Self(0)
        }
        pub fn pin(self, pin: u8) -> Self {
            Self(self.0 | (1 << pin))
        }
        pub fn pins_from_mask(self, mask: u32) -> Self {
            Self(mask)
        }
    }
    pub struct ResourceGrant {
        pub grant_id: u32,
    }
    pub trait BioResources {
        fn claim_resources(&self, s: &ResourceSpec) -> Result<ResourceGrant, ()>;
        fn release_resources(&self, id: u32) -> Result<(), ()>;
    }
}
pub mod bio {
    use super::{bio_resources::*, *};
    pub struct Bio;
    impl Bio {
        pub fn new() -> Self {
            Self
        }
    }
    impl BioResources for Bio {
        fn claim_resources(&self, s: &ResourceSpec) -> Result<ResourceGrant, ()> {
            assert!(matches!(s.0, 0x1c00_0030 | 0x1000_0820));
            if OWN.swap(true, Ordering::SeqCst) {
                Err(())
            } else {
                Ok(ResourceGrant { grant_id: 1 })
            }
        }
        fn release_resources(&self, grant: u32) -> Result<(), ()> {
            assert_eq!(grant, 1);
            if RELEASE_FAIL.load(Ordering::SeqCst) {
                return Err(());
            }
            assert!(OWN.swap(false, Ordering::SeqCst));
            Ok(())
        }
    }
}
#[path = "../../examples/counter_capture_8bit/dabao-console/replacement/apps-dabao/dabao-console/src/cmds/counter.rs"]
mod counter;
#[path = "../../examples/serial_pdm_8bit/dabao-console/replacement/apps-dabao/dabao-console/src/cmds/serialpdm.rs"]
mod fixture;
static SERIAL: Mutex<()> = Mutex::new(());
fn wait_tick() {
    let start = Instant::now();
    while !LOG
        .lock()
        .unwrap()
        .iter()
        .any(|x| *x == (IoxPort::PC, 11, true))
    {
        assert!(start.elapsed() < Duration::from_secs(2));
        std::thread::yield_now();
    }
}
#[test]
fn interactive_level_and_reset_leave_clock_quiet_then_resume() {
    let _guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    LOG.lock().unwrap().clear();
    OWN.store(true, Ordering::SeqCst);
    assert!(fixture::run(&["init"]).contains("unavailable"));
    assert!(LOG.lock().unwrap().is_empty());
    OWN.store(false, Ordering::SeqCst);
    for _ in 0..2 {
        assert!(fixture::run(&["init"]).contains("ready"));
        assert!(fixture::run(&["start"]).contains("first"));
        fixture::run(&["level", "0"]);
        fixture::run(&["reset"]);
        fixture::run(&["start"]);
        LOG.lock().unwrap().clear();
        wait_tick();
        assert_eq!(fixture::run(&["level", "165"]), "Latched 165");
        fixture::run(&["reset"]);
        fixture::run(&["stop"]);
        let log = LOG.lock().unwrap().clone();
        let first = log
            .iter()
            .position(|e| (e.0, e.1) == (IoxPort::PB, 5))
            .unwrap();
        let last = log
            .iter()
            .rposition(|e| *e == (IoxPort::PB, 4, false))
            .unwrap();
        assert!(!log[first..=last]
            .iter()
            .any(|e| e.1 == 11 && e.0 == IoxPort::PC));
        let mut byte = 0u8;
        for e in &log[first..=last] {
            if e.0 == IoxPort::PB && e.1 == 5 {
                byte = (byte << 1) | u8::from(e.2);
            }
        }
        assert_eq!(byte, 165);
        let reset = log
            .iter()
            .rposition(|e| *e == (IoxPort::PC, 10, false))
            .unwrap();
        assert_eq!(log[reset + 1], (IoxPort::PC, 10, true));
        assert_eq!(
            log.iter()
                .rev()
                .find(|e| (e.0, e.1) == (IoxPort::PC, 11))
                .map(|e| e.2),
            Some(false)
        );
        std::thread::sleep(Duration::from_millis(4));
        assert_eq!(LOG.lock().unwrap().len(), log.len());
        fixture::close().unwrap();
        assert!(!OWN.load(Ordering::SeqCst));
    }
}

#[test]
fn release_failure_preserves_grant_for_retry() {
    let _guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    for run in [counter::run as fn(&[&str]) -> String, fixture::run] {
        OWN.store(true, Ordering::SeqCst);
        LOG.lock().unwrap().clear();
        assert!(run(&["init"]).contains("unavailable"));
        assert!(LOG.lock().unwrap().is_empty());
        OWN.store(false, Ordering::SeqCst);
        run(&["init"]);
        RELEASE_FAIL.store(true, Ordering::SeqCst);
        assert!(run(&["close"]).contains("failed"));
        assert!(OWN.load(Ordering::SeqCst));
        let before = LOG.lock().unwrap().len();
        run(&["init"]);
        run(&["reset"]);
        assert_eq!(before, LOG.lock().unwrap().len());
        RELEASE_FAIL.store(false, Ordering::SeqCst);
        run(&["close"]);
        assert!(!OWN.load(Ordering::SeqCst));
        run(&["init"]);
        assert!(OWN.load(Ordering::SeqCst));
        run(&["close"]);
    }
}

#[test]
fn disconnected_worker_reports_failure_and_can_recover() {
    let _guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    assert!(fixture::run(&["init"]).contains("ready"));
    CRASH.store(true, Ordering::SeqCst);
    assert!(fixture::run(&["reset"]).contains("stopped"));
    fixture::run(&["close"]);
    assert!(!OWN.load(Ordering::SeqCst));
    assert!(fixture::run(&["init"]).contains("ready"));
    fixture::run(&["close"]);
}
