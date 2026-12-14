include!("console_gpio_mock.rs");
use std::time::{Duration, Instant};
#[path = "fixtures/legacy-console/counter.rs"]
mod counter;
#[path = "fixtures/legacy-console/serialpdm.rs"]
mod fixture;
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
    let mut host = None;
    LOG.lock().unwrap().clear();
    OWN.store(true, Ordering::SeqCst);
    assert!(fixture::run(&mut host, &["init"]).contains("unavailable"));
    assert!(LOG.lock().unwrap().is_empty());
    OWN.store(false, Ordering::SeqCst);
    for _ in 0..2 {
        assert!(fixture::run(&mut host, &["init"]).contains("ready"));
        assert!(fixture::run(&mut host, &["start"]).contains("first"));
        fixture::run(&mut host, &["level", "0"]);
        fixture::run(&mut host, &["reset"]);
        fixture::run(&mut host, &["start"]);
        LOG.lock().unwrap().clear();
        wait_tick();
        assert_eq!(fixture::run(&mut host, &["level", "165"]), "Latched 165");
        fixture::run(&mut host, &["reset"]);
        fixture::run(&mut host, &["stop"]);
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
        fixture::close(&mut host).unwrap();
        assert!(!OWN.load(Ordering::SeqCst));
    }
}

#[test]
fn release_failure_preserves_grant_for_retry() {
    let _guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let (mut counter_host, mut pdm_host) = (None, None);
    let mut count = |args: &[&str]| counter::run(&mut counter_host, args);
    let mut pdm = |args: &[&str]| fixture::run(&mut pdm_host, args);
    for run in [&mut count as &mut dyn FnMut(&[&str]) -> String, &mut pdm] {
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
    let mut host = None;
    assert!(fixture::run(&mut host, &["init"]).contains("ready"));
    CRASH.store(true, Ordering::SeqCst);
    assert!(fixture::run(&mut host, &["reset"]).contains("stopped"));
    fixture::run(&mut host, &["close"]);
    assert!(!OWN.load(Ordering::SeqCst));
    assert!(fixture::run(&mut host, &["init"]).contains("ready"));
    fixture::run(&mut host, &["close"]);
}
