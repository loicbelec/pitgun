//! Only this composition root selects the game contracts for the Pitgun CLI.
mod racing;
pub(super) use pitgun_connect::ConnectArgs;

pub(super) fn run(args: ConnectArgs) -> anyhow::Result<()> {
    pitgun_connect::run(args, racing::ADAPTERS)
}
