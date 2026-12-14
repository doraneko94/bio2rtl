// Execute the distributed worker and parser with recorded HAL calls, without owning real GPIO.
extern crate self as bao1x_api;
extern crate self as bao1x_hal;
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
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
static DIRECTIONS: Mutex<Vec<(IoxPort, u8, bool)>> = Mutex::new(Vec::new());
static CLAIMS: Mutex<Vec<u32>> = Mutex::new(Vec::new());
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
        port: IoxPort,
        bit: u8,
        dir: Option<IoxDir>,
        _: Option<IoxFunction>,
        _: Option<()>,
        _: Option<()>,
        _: Option<()>,
        _: Option<()>,
    ) {
        assert!(OWN.load(Ordering::SeqCst));
        DIRECTIONS
            .lock()
            .unwrap()
            .push((port, bit, matches!(dir, Some(IoxDir::Output))));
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
            CLAIMS.lock().unwrap().push(s.0);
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
static SERIAL: Mutex<()> = Mutex::new(());
