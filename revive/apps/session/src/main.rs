use revive_core::Paths;
use revive_session::{bootcheck, supervisor};

fn main() {
    let paths = Paths::from_env();
    let code = match std::env::args().nth(1).as_deref() {
        // Run every boot by /etc/init.d/revive-boot (S94): 0 = Revive, anything else = stock UI.
        Some("--boot-check") => bootcheck::run(&paths),
        None => supervisor::run(&paths),
        Some("--version") => {
            println!("revive v2 revive-session {}", env!("CARGO_PKG_VERSION"));
            0
        }
        Some(other) => {
            eprintln!("revive-session: unknown argument {other}\nusage: revive-session [--boot-check | --version]");
            2
        }
    };
    std::process::exit(code);
}
