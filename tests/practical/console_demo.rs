// Compile the three files copied onto the pinned Xous checkout. Only the shell,
// timer and GPIO services are host doubles. Each call creates a new Test.
#![allow(dead_code, unexpected_cfgs, unused_imports)]
include!("console_gpio_mock.rs");
include!("console_shell_mock.rs");
use std::time::{Duration, Instant};

#[path = "../../examples/dabao-console/replacement/apps-dabao/dabao-console/src/cmds/test.rs"]
mod demo;

// This host environment deliberately has no BIO firmware or configuration store.
struct CommonEnv {
    ticktimer: Ticktimer,
    echo: AtomicBool,
}

fn console() -> CommonEnv {
    CommonEnv {
        ticktimer: Ticktimer,
        echo: AtomicBool::new(false),
    }
}

fn run(env: &mut CommonEnv, args: &str) -> String {
    demo::Test {}.process(args.into(), env).unwrap().unwrap()
}

#[test]
fn drives_test_signals_without_a_loaded_bio() {
    use IoxPort::PB;
    let _serial = SERIAL.lock().unwrap();
    let mut env = console();
    assert!(run(&mut env, "counter init").contains("COUNT high"));
    LOG.lock().unwrap().clear();
    assert!(run(&mut env, "counter count 1").contains("complete"));
    assert_eq!(*LOG.lock().unwrap(), [(PB, 5, false), (PB, 5, true)]);
    assert_eq!(run(&mut env, "counter close"), "Released");
    assert!(run(&mut env, "serialpdm init").contains("ready"));
    LOG.lock().unwrap().clear();
    assert_eq!(run(&mut env, "serialpdm level 165"), "Latched 165");
    assert!(LOG
        .lock()
        .unwrap()
        .ends_with(&[(PB, 4, true), (PB, 4, false)]));
    assert!(run(&mut env, "serialpdm close").contains("released"));
}

#[test]
fn counter_edges_hold_capture_and_release() {
    use IoxPort::{PB, PC};
    let _serial = SERIAL.lock().unwrap();
    let mut env = console();
    for args in ["", "unknown"] {
        let help = run(&mut env, args);
        for text in ["freemem", "env", "test serialpdm init", "test counter init"] {
            assert!(help.contains(text));
        }
    }
    run(&mut env, "echo");
    assert!(env.echo.load(Ordering::SeqCst));
    assert!(run(&mut env, " counter   init ").contains("COUNT high"));
    assert!(OWN.load(Ordering::SeqCst));
    assert_eq!(
        CLAIMS.lock().unwrap().last(),
        Some(&((1 << 5) | (1 << 28) | (1 << 11)))
    );
    LOG.lock().unwrap().clear();
    for args in [
        "counter count",
        "counter count -1",
        "counter reset extra",
        "serialpdm init",
    ] {
        run(&mut env, args);
    }
    assert!(LOG.lock().unwrap().is_empty());
    let mut count = 0;
    let mut display = 0;
    for (cmd, pin, active, pulses, expected) in [
        ("counter reset", (PB, 11), true, 1, 0),
        (" counter   count 6 ", (PB, 5), false, 6, 0),
        ("counter capture", (PC, 12), true, 1, 6),
        ("counter count 3", (PB, 5), false, 3, 6),
        ("counter capture", (PC, 12), true, 1, 9),
        ("counter reset", (PB, 11), true, 1, 0),
    ] {
        assert!(run(&mut env, cmd).contains("complete"));
        let edges = std::mem::take(&mut *LOG.lock().unwrap());
        assert_eq!(
            edges,
            [(pin.0, pin.1, active), (pin.0, pin.1, !active)].repeat(pulses)
        );
        for e in edges {
            match e {
                (PB, 11, true) => {
                    count = 0;
                    display = 0;
                }
                (PB, 5, false) => count += 1,
                (PC, 12, true) => display = count,
                _ => (),
            }
        }
        assert_eq!(display, expected);
    }
    assert_eq!(run(&mut env, "counter close"), "Released");
    assert!(!OWN.load(Ordering::SeqCst));
}

#[test]
fn pdm_worker_commits_msb_first_at_idle_tick_and_stops() {
    use IoxPort::{PB, PC};
    let _serial = SERIAL.lock().unwrap();
    let mut env = console();
    assert!(run(&mut env, "serialpdm init").contains("ready"));
    assert_eq!(
        CLAIMS.lock().unwrap().last(),
        Some(&((1 << 5) | (1 << 28) | (1 << 4) | (1 << 26) | (1 << 27)))
    );
    assert!(run(&mut env, "serialpdm start").contains("first"));
    LOG.lock().unwrap().clear();
    for bad in ["level", "level -1", "level 256", "level 4 extra", "start x"] {
        run(&mut env, &format!("serialpdm {bad}"));
    }
    assert!(LOG.lock().unwrap().is_empty());
    assert_eq!(run(&mut env, "serialpdm level 0"), "Latched 0");
    assert!(run(&mut env, "serialpdm reset").contains("cleared"));
    assert!(run(&mut env, "serialpdm start").contains("enabled"));
    let deadline = Instant::now() + Duration::from_secs(3);
    while !LOG.lock().unwrap().contains(&(PC, 11, true)) {
        assert!(Instant::now() < deadline);
        std::thread::yield_now();
    }
    for n in [64, 128, 192, 255, 0] {
        assert_eq!(
            run(&mut env, &format!("serialpdm level {n}")),
            format!("Latched {n}")
        );
    }
    assert_eq!(run(&mut env, "serialpdm stop"), "TICK low");
    let edges = LOG.lock().unwrap().clone();
    std::thread::sleep(Duration::from_millis(4));
    assert_eq!(edges, *LOG.lock().unwrap());
    let mut tick = false;
    let mut control = Vec::new();
    let mut shifting = false;
    for (port, pin, high) in edges {
        if (port, pin) == (PC, 11) {
            assert!(!shifting);
            assert_ne!(tick, high);
            tick = high;
        } else {
            assert!(!tick);
            if (port, pin) == (PB, 5) {
                shifting = true;
            }
            if (port, pin, high) == (PB, 4, false) {
                shifting = false;
            }
            control.push((port, pin, high));
        }
    }
    assert!(!tick);
    let mut expected = Vec::new();
    for (i, n) in [0, 64, 128, 192, 255, 0].iter().enumerate() {
        for bit in (0..8).rev() {
            expected.extend([
                (PB, 5, n & (1 << bit) != 0),
                (PC, 12, true),
                (PC, 12, false),
            ]);
        }
        expected.extend([(PB, 4, true), (PB, 4, false)]);
        if i == 0 {
            expected.extend([(PC, 10, false), (PC, 10, true)]);
        }
    }
    assert_eq!(control, expected);
    assert!(run(&mut env, "serialpdm close").contains("released"));
    assert!(!OWN.load(Ordering::SeqCst));
}

#[test]
fn failed_claim_release_and_worker_exit_allow_retry_then_switch() {
    use IoxPort::{PB, PC};
    let _serial = SERIAL.lock().unwrap();
    let mut state = console();
    for (name, other, pins) in [
        ("counter", "serialpdm", &[(PB, 5), (PC, 12), (PB, 11)][..]),
        (
            "serialpdm",
            "counter",
            &[(PB, 5), (PC, 12), (PB, 4), (PC, 10), (PC, 11)][..],
        ),
    ] {
        LOG.lock().unwrap().clear();
        OWN.store(true, Ordering::SeqCst); // a different grant owns these pins
        assert!(run(&mut state, &format!("{name} init")).contains("unavailable"));
        assert!(LOG.lock().unwrap().is_empty());
        OWN.store(false, Ordering::SeqCst);
        run(&mut state, &format!("{name} init"));
        for op in ["init", "close", "reset"] {
            assert!(run(&mut state, &format!("{other} {op}")).contains(&format!("{name} close")));
        }
        RELEASE_FAIL.store(true, Ordering::SeqCst);
        DIRECTIONS.lock().unwrap().clear();
        let reason = if name == "serialpdm" {
            CRASH.store(true, Ordering::SeqCst);
            run(&mut state, "serialpdm reset")
        } else {
            run(&mut state, "counter close")
        };
        assert!(reason.contains("release failed"), "{reason}");
        assert_eq!(
            *DIRECTIONS.lock().unwrap(),
            pins.iter().map(|&(p, b)| (p, b, false)).collect::<Vec<_>>()
        );
        assert!(OWN.load(Ordering::SeqCst));
        assert!(run(&mut state, &format!("{other} init")).contains(&format!("{name} close")));
        RELEASE_FAIL.store(false, Ordering::SeqCst);
        assert!(run(&mut state, &format!("{name} close"))
            .to_lowercase()
            .contains("released"));
        assert!(!OWN.load(Ordering::SeqCst));
    }
    run(&mut state, "counter init");
    assert!(OWN.load(Ordering::SeqCst));
    run(&mut state, "counter close");
}
