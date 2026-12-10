//! Replay the compiler passes on the original mnemonic-only test corpus.
fn main() -> std::process::ExitCode {
    bio2rtl::disassembly::historical_regression_cli()
}
