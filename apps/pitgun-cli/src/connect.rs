//! Only this composition root selects the game contracts for the Pitgun CLI.
mod analyst;
mod practice;
mod racing;
pub(super) use pitgun_connect::ConnectArgs;

pub(super) fn run(args: ConnectArgs) -> anyhow::Result<()> {
    let mut adapters = racing::adapters();
    adapters.push(racing::strategy_adapter()?);
    adapters.push(analyst::adapter()?);
    adapters.push(analyst::performance_adapter()?);
    adapters.push(analyst::trackside_adapter()?);
    adapters.push(practice::adapter()?);
    pitgun_connect::run(args, &adapters)
}
