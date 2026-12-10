fn main() {
    // The boot script runs `revive-session --boot-check`; exit 0 would skip the
    // stock UI. This stub is not a session yet, so ask for the stock UI (exit 1).
    if std::env::args().nth(1).as_deref() == Some("--boot-check") {
        std::process::exit(1);
    }
    println!("revive v2 revive-session {}", env!("CARGO_PKG_VERSION"));
}
