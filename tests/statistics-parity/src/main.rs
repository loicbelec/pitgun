use pitgun_statistics_parity::statistic;

fn main() {
    for window in 0..53 {
        for metric in 0..6 {
            println!("{}", statistic(window, metric));
        }
    }
}
