// Included by the counter verification procedure in the pinned Xous host harness.
#[test]
fn cleared_counter_stays_stopped_on_next_boot() {
    let image = std::fs::read(std::env::var("COUNTER_BIN").unwrap()).unwrap();
    saved_board();
    let mut loader = boot();
    assert_eq!(command(&mut loader, "ready"), "OK");
    assert_eq!(
        command(&mut loader, "pin 1 2 3 16 17 18 19 23 24 26 27"),
        "OK"
    );
    assert_eq!(command(&mut loader, "clk 50000"), "OK");
    receive_chunks(&mut loader, &image);
    assert_eq!(command(&mut loader, "pad"), "SUCCESS");
    assert_eq!(command(&mut loader, "reload"), "BIO load successful");
    board(|b| {
        assert!(b.running);
        assert_eq!(b.core_image, padded(&image));
    });
    assert_eq!(command(&mut loader, "clear"), "CLEAR");
    board(|b| {
        assert!(!b.running);
        assert!(b.owned.is_empty());
        assert_eq!(b.keys[&dabao::APP_BIO_CODE_VALID], [0; 32]);
    });
    drop(loader);
    let _powered_up = boot();
    board(|b| {
        assert_eq!(b.starts, 0);
        assert!(!b.running);
        assert!(b.owned.is_empty());
    });
}
