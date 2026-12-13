// Host stimulus. The normal BIO loader owns its core, instruction image and BIO pads.
use bao1x_api::bio_resources::{BioResources, ResourceGrant, ResourceSpec};
use bao1x_api::{IoSetup, IoxDir, IoxFunction, IoxHal, IoxPort, IoxValue};
use bao1x_hal::bio::Bio;
use std::sync::{mpsc, Mutex};
use std::time::{Duration, Instant};

type Pin = (IoxPort, u8);
const DATA: Pin = (IoxPort::PB, 5);
const SHIFT: Pin = (IoxPort::PC, 12);
const LATCH: Pin = (IoxPort::PB, 4);
const RESET_N: Pin = (IoxPort::PC, 10);
const TICK: Pin = (IoxPort::PC, 11);
const PINS: [Pin; 5] = [DATA, SHIFT, LATCH, RESET_N, TICK];

enum Command {
    Level(u8),
    Reset,
    Start,
    Stop,
    Close,
}
type Request = (Command, mpsc::Sender<String>);
struct Worker {
    tx: mpsc::Sender<Request>,
    thread: std::thread::JoinHandle<()>,
}
struct Host {
    grant: ResourceGrant,
    worker: Option<Worker>,
}
static HOST: Mutex<Option<Host>> = Mutex::new(None);

fn drive(io: &IoxHal, (port, pin): Pin, high: bool) {
    io.set_gpio_pin_value(port, pin, if high { IoxValue::High } else { IoxValue::Low });
}
fn dwell() {
    std::thread::sleep(Duration::from_millis(2));
}
fn pulse(io: &IoxHal, pin: Pin) {
    drive(io, pin, true);
    dwell();
    drive(io, pin, false);
    dwell();
}

// Xous std sleep is millisecond-granular. Calibrate a bounded sub-ms delay using
// the monotonic timer. Descheduling stretches a phase; never issue catch-up pulses.
fn half_tick(iterations: u32) {
    for _ in 0..iterations {
        std::hint::spin_loop();
    }
}
fn calibrate() -> u32 {
    let mut fastest = 1;
    for _ in 0..3 {
        let start = Instant::now();
        let mut loops = 0u64;
        while start.elapsed() < Duration::from_millis(24) {
            half_tick(2048);
            loops += 2048;
        }
        fastest = fastest.max((loops * 500 / start.elapsed().as_micros().max(1) as u64) as u32);
    }
    fastest
}

fn worker(rx: mpsc::Receiver<Request>, ready: mpsc::Sender<()>) {
    let io = IoxHal::new();
    for pin in PINS {
        drive(&io, pin, false);
        io.setup_pin(
            pin.0,
            pin.1,
            Some(IoxDir::Output),
            Some(IoxFunction::Gpio),
            None,
            None,
            None,
            None,
        );
    }
    let iterations = calibrate();
    let mut ticking = false;
    let mut trained = false;
    let mut cleared = false;
    if ready.send(()).is_ok() {
        loop {
            let req = if ticking {
                match rx.try_recv() {
                    Ok(req) => req,
                    Err(mpsc::TryRecvError::Disconnected) => break,
                    Err(mpsc::TryRecvError::Empty) => {
                        drive(&io, TICK, true);
                        half_tick(iterations);
                        drive(&io, TICK, false);
                        half_tick(iterations);
                        std::thread::yield_now();
                        continue;
                    }
                }
            } else {
                match rx.recv() {
                    Ok(req) => req,
                    Err(_) => break,
                }
            };
            let (cmd, done) = req;
            let msg = match cmd {
                Command::Level(n) => {
                    for bit in (0..8).rev() {
                        drive(&io, DATA, n & (1 << bit) != 0);
                        dwell();
                        pulse(&io, SHIFT);
                    }
                    pulse(&io, LATCH);
                    trained = true;
                    format!("Latched {}", n)
                }
                Command::Reset => {
                    drive(&io, RESET_N, false);
                    dwell();
                    drive(&io, RESET_N, true);
                    dwell();
                    cleared = true;
                    "Residue and output cleared".into()
                }
                Command::Start if trained && cleared => {
                    ticking = true;
                    "TICK enabled (1 kHz target)".into()
                }
                Command::Start => "Set level and reset first".into(),
                Command::Stop => {
                    ticking = false;
                    "TICK low".into()
                }
                Command::Close => {
                    let _ = done.send("Stopped".into());
                    break;
                }
            };
            let _ = done.send(msg);
        }
    }
}

fn shutdown(slot: &mut Option<Host>) -> Result<(), String> {
    let Some(host) = slot.as_mut() else {
        return Ok(());
    };
    let mut stopped_unexpectedly = false;
    if let Some(worker) = host.worker.take() {
        let (done, reply) = mpsc::channel();
        let acknowledged = worker.tx.send((Command::Close, done)).is_ok() && reply.recv().is_ok();
        stopped_unexpectedly = worker.thread.join().is_err() || !acknowledged;
    }
    let io = IoxHal::new();
    for (port, pin) in PINS {
        io.setup_pin(
            port,
            pin,
            Some(IoxDir::Input),
            Some(IoxFunction::Gpio),
            None,
            None,
            None,
            None,
        );
    }
    Bio::new()
        .release_resources(host.grant.grant_id)
        .map_err(|e| format!("Host pad release failed: {:?}; retry close", e))?;
    *slot = None;
    if stopped_unexpectedly {
        Err("Stimulus worker stopped unexpectedly; host pads released".into())
    } else {
        Ok(())
    }
}

pub(super) fn close() -> Result<(), String> {
    shutdown(&mut HOST.lock().unwrap())
}

pub(super) const USAGE: &str = "test serialpdm init | level <0..255> | reset | start | stop | close";

pub(super) fn run(args: &[&str]) -> String {
    let mut slot = HOST.lock().unwrap();
    if args == ["close"] {
        return shutdown(&mut slot)
            .map(|()| "Host pads released".into())
            .unwrap_or_else(|e| e);
    }
    if args == ["init"] {
        if let Some(host) = slot.as_ref() {
            return if host
                .worker
                .as_ref()
                .is_some_and(|w| !w.thread.is_finished())
            {
                "Host pads already initialized".into()
            } else {
                "Retry test serialpdm close first".into()
            };
        }
        let claim = ResourceSpec::new("serial modulator host stimulus")
            .pins_from_mask((1 << 5) | (1 << 28) | (1 << 4) | (1 << 26) | (1 << 27));
        let grant = match Bio::new().claim_resources(&claim) {
            Ok(g) => g,
            Err(e) => return format!("Host pads unavailable: {:?}", e),
        };
        let host = slot.insert(Host {
            grant,
            worker: None,
        });
        let (tx, rx) = mpsc::channel();
        let (ready, reply) = mpsc::channel();
        let error = match std::thread::Builder::new().spawn(move || worker(rx, ready)) {
            Ok(thread) => {
                host.worker = Some(Worker { tx, thread });
                if reply.recv().is_ok() {
                    return "Host pads ready, TICK low, reset asserted".into();
                }
                "Stimulus worker stopped"
            }
            Err(_) => "Worker unavailable",
        };
        return shutdown(&mut slot).err().unwrap_or_else(|| error.into());
    }
    let cmd = match args {
        ["level", n] => match n.parse::<u8>() {
            Ok(v) => Command::Level(v),
            Err(_) => return "Expected 0..255".into(),
        },
        ["reset"] => Command::Reset,
        ["start"] => Command::Start,
        ["stop"] => Command::Stop,
        _ => return USAGE.into(),
    };
    let Some(worker) = slot.as_ref().and_then(|h| h.worker.as_ref()) else {
        return "Run test serialpdm init first (retry close if release failed)".into();
    };
    let (done, reply) = mpsc::channel();
    if worker.tx.send((cmd, done)).is_ok() {
        if let Ok(msg) = reply.recv() {
            return msg;
        }
    }
    shutdown(&mut slot)
        .err()
        .unwrap_or_else(|| "Stimulus worker stopped".into())
}
