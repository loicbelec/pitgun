// Exported only by this probe. The framework library needs no test ABI.
use pitgun_core::OnlineStats;

#[unsafe(no_mangle)]
pub extern "C" fn statistic(window: u32, metric: u32) -> u64 {
    let mut stats = OnlineStats::default();
    for i in window * 704..(window + 1) * 704 {
        stats.push(f64::from((i * 17) % 997) / 10.0);
    }
    match metric {
        0 => stats.count(),
        1 => stats.min().unwrap().to_bits(),
        2 => stats.max().unwrap().to_bits(),
        3 => stats.mean().unwrap().to_bits(),
        4 => stats.sum().to_bits(),
        5 => stats.population_stddev().unwrap().to_bits(),
        _ => unreachable!(),
    }
}
