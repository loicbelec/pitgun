//! Only this composition root selects the game contracts for the Pitgun CLI.
mod analyst;
mod practice;
mod racing;
pub(super) use pitgun_connect::ConnectArgs;
use std::io::{self, IsTerminal};

const WORDMARK: &str = r"  ___  _ _
 | _ \(_) |_ __ _ _  _ _ _
 |  _/| |  _/ _` | || | ' \
 |_|  |_|\__\__, |\_,_|_||_|
            |___/";

pub(super) fn run(args: ConnectArgs) -> anyhow::Result<()> {
    if args.is_pairing() && io::stdin().is_terminal() && io::stdout().is_terminal() {
        println!("{WORDMARK}\n  CONNECT · v{}\n", env!("CARGO_PKG_VERSION"));
    }

    let mut adapters = racing::adapters();
    adapters.push(racing::strategy_adapter()?);
    adapters.push(analyst::adapter()?);
    adapters.push(analyst::performance_adapter()?);
    adapters.push(analyst::trackside_adapter()?);
    adapters.push(practice::adapter()?);
    pitgun_connect::run(args, &adapters)
}
