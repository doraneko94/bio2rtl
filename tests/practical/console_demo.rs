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

fn wait_for_tick(after: usize) {
    let deadline = Instant::now() + Duration::from_secs(3);
    while !LOG.lock().unwrap()[after..].contains(&(IoxPort::PC, 11, true)) {
        assert!(Instant::now() < deadline, "TICK did not start");
        std::thread::yield_now();
    }
}

#[test]
fn drives_test_signals_without_a_loaded_bio() {
    use IoxPort::{PB, PC};
    let _serial = SERIAL.lock().unwrap();
    let mut env = console();
    LOG.lock().unwrap().clear();
    assert!(run(&mut env, "counter count").contains("complete"));
    assert_eq!(
        *LOG.lock().unwrap(),
        [
            (PB, 5, true),
            (PC, 12, false),
            (PB, 11, false),
            (PB, 5, false),
            (PB, 5, true)
        ]
    );
    assert_eq!(run(&mut env, "close"), "Released");
    LOG.lock().unwrap().clear();
    assert_eq!(run(&mut env, "serialpdm level 165"), "Latched 165");
    wait_for_tick(0);
    assert_eq!(run(&mut env, "close"), "Released");
    let edges = LOG.lock().unwrap();
    assert_eq!(
        &edges[..5],
        &[
            (PB, 5, false),
            (PC, 12, false),
            (PB, 4, false),
            (PC, 10, false),
            (PC, 11, false)
        ]
    );
    // First use latches all eight bits and releases reset before the first TICK.
    assert_eq!(
        &edges[29..32],
        &[(PB, 4, true), (PB, 4, false), (PC, 10, true)]
    );
    assert!(!edges[..32].contains(&(PC, 11, true)));
}

#[test]
fn counter_edges_hold_capture_and_release() {
    use IoxPort::{PB, PC};
    let _serial = SERIAL.lock().unwrap();
    let mut env = console();
    for args in ["", "unknown"] {
        let help = run(&mut env, args);
        for text in [
            "freemem",
            "env",
            "test serialpdm level",
            "test counter count",
            "test close",
        ] {
            assert!(help.contains(text));
        }
    }
    run(&mut env, "echo");
    assert!(env.echo.load(Ordering::SeqCst));
    let claims = CLAIMS.lock().unwrap().len();
    let writes = LOG.lock().unwrap().len();
    for args in [
        "counter count -1",
        "counter count 2 extra",
        "counter reset extra",
        "counter init",
        "serialpdm level",
        "serialpdm level -1",
        "serialpdm level 256",
        "serialpdm level 4 extra",
        "serialpdm start",
        "serialpdm stop",
        "close extra",
    ] {
        run(&mut env, args);
    }
    assert_eq!(CLAIMS.lock().unwrap().len(), claims);
    assert_eq!(LOG.lock().unwrap().len(), writes);
    LOG.lock().unwrap().clear();
    let mut count = 0;
    let mut display = 0;
    for (index, (cmd, pin, active, pulses, expected)) in [
        ("counter reset", (PB, 11), true, 1, 0),
        (" counter   count 6 ", (PB, 5), false, 6, 0),
        ("counter capture", (PC, 12), true, 1, 6),
        ("counter count 3", (PB, 5), false, 3, 6),
        ("counter capture", (PC, 12), true, 1, 9),
        ("counter reset", (PB, 11), true, 1, 0),
    ]
    .into_iter()
    .enumerate()
    {
        assert!(run(&mut env, cmd).contains("complete"));
        let mut edges = std::mem::take(&mut *LOG.lock().unwrap());
        if index == 0 {
            assert_eq!(
                &edges[..3],
                &[(PB, 5, true), (PC, 12, false), (PB, 11, false)]
            );
            edges.drain(..3);
        }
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
    assert_eq!(
        &CLAIMS.lock().unwrap()[claims..],
        &[(1 << 5) | (1 << 28) | (1 << 11)]
    );
    assert_eq!(run(&mut env, "close"), "Released");
    assert!(!OWN.load(Ordering::SeqCst));
}

#[test]
fn pdm_worker_commits_msb_first_at_idle_tick_and_stops() {
    use IoxPort::{PB, PC};
    let _serial = SERIAL.lock().unwrap();
    let mut env = console();
    assert!(run(&mut env, "serialpdm reset").contains("cleared"));
    assert_eq!(
        CLAIMS.lock().unwrap().last(),
        Some(&((1 << 5) | (1 << 28) | (1 << 4) | (1 << 26) | (1 << 27)))
    );
    LOG.lock().unwrap().clear();
    for bad in ["level", "level -1", "level 256", "level 4 extra", "start x"] {
        run(&mut env, &format!("serialpdm {bad}"));
    }
    assert!(LOG.lock().unwrap().is_empty());
    assert_eq!(run(&mut env, "serialpdm level 0"), "Latched 0");
    wait_for_tick(0);
    assert!(run(&mut env, "serialpdm reset").contains("cleared"));
    let after_reset = LOG.lock().unwrap().len();
    wait_for_tick(after_reset);
    for n in [64, 128, 192, 255, 0] {
        assert_eq!(
            run(&mut env, &format!("serialpdm level {n}")),
            format!("Latched {n}")
        );
    }
    assert_eq!(run(&mut env, "close"), "Released");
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
            expected.extend([(PC, 10, true), (PC, 10, false), (PC, 10, true)]);
        }
    }
    assert_eq!(control, expected);
    assert_eq!(run(&mut env, "close"), "Released");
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
        assert!(run(&mut state, &format!("{name} reset")).contains("unavailable"));
        assert!(LOG.lock().unwrap().is_empty());
        OWN.store(false, Ordering::SeqCst);
        run(&mut state, &format!("{name} reset"));
        LOG.lock().unwrap().clear();
        assert!(run(&mut state, &format!("{other} reset")).contains("test close"));
        assert!(LOG.lock().unwrap().is_empty());
        RELEASE_FAIL.store(true, Ordering::SeqCst);
        DIRECTIONS.lock().unwrap().clear();
        let reason = if name == "serialpdm" {
            CRASH.store(true, Ordering::SeqCst);
            run(&mut state, "serialpdm reset")
        } else {
            run(&mut state, "close")
        };
        assert!(reason.contains("release failed"), "{reason}");
        assert_eq!(
            *DIRECTIONS.lock().unwrap(),
            pins.iter().map(|&(p, b)| (p, b, false)).collect::<Vec<_>>()
        );
        assert!(OWN.load(Ordering::SeqCst));
        assert!(run(&mut state, &format!("{other} reset")).contains("test close"));
        let writes = LOG.lock().unwrap().len();
        assert!(run(&mut state, &format!("{name} reset")).contains("test close"));
        assert_eq!(LOG.lock().unwrap().len(), writes);
        RELEASE_FAIL.store(false, Ordering::SeqCst);
        assert!(run(&mut state, "close").to_lowercase().contains("released"));
        assert!(!OWN.load(Ordering::SeqCst));
    }
    run(&mut state, "counter capture");
    assert!(OWN.load(Ordering::SeqCst));
    run(&mut state, "close");
}
