// Compiled by upstream_matrix.py together with the pinned host-test services.
fn main() {
    use std::io::{self, BufRead};
    let mut args = std::env::args().skip(1);
    let mut expected = std::fs::read(args.next().unwrap()).unwrap();
    expected.resize(3840, 0);
    let scenario = args.next().unwrap();
    let mut loader = loader::BioLoader::new();
    let mut env = CommonEnv::default();
    for line in io::stdin().lock().lines() {
        let line = line.unwrap();
        if line == "@audit" {
            let (stored, ran) = board(|b| {
                let contents: Vec<_> = dabao::APP_BIO_CODE_INDICES
                    .flat_map(|k| *b.keys.get(&k).unwrap_or(&[0; 32])).collect();
                (contents == expected, b.running && b.core_image == expected)
            });
            drop(loader);
            board(|b| {
                let keys = std::mem::take(&mut b.keys);
                *b = Board { keys, ..Board::default() };
            });
            let _reboot = loader::BioLoader::new();
            let booted = board(|b| b.running && b.core_image == expected);
            println!("{stored} {ran} {booted}");
            return;
        }
        let cmd = line.strip_prefix("bio ").unwrap();
        if scenario == "pin_failure" && cmd.starts_with("pin ") {
            board(|b| b.faults.push_back(Fault::Write(dabao::APP_BIO_PINS_INDEX)));
        }
        println!("{}", loader.process(cmd.to_string(), &mut env).unwrap().unwrap());
    }
}
