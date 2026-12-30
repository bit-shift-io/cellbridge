//! Numbers as people read them. Shared so every shell shows the same text.

const UNITS: [&str; 6] = ["B", "KiB", "MiB", "GiB", "TiB", "PiB"];

/// Binary units: under 1 KiB stays in bytes, under ten shows one decimal
/// (`1.2 MiB`), larger values are whole (`340 KiB`).
pub fn format_bytes(bytes: u64) -> String {
    if bytes < 1024 { return format!("{bytes} B"); }
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 { value /= 1024.0; unit += 1; }
    let text = if value >= 10.0 { format!("{value:.0}") } else {
        let one = format!("{value:.1}");
        one.strip_suffix(".0").map(str::to_string).unwrap_or(one)
    };
    format!("{text} {}", UNITS[unit])
}

/// Bytes per second as decimal megabits per second (1 Mbps = 10^6 bits).
/// Ten and above are whole; below ten keep one decimal, dropping a trailing
/// `.0`. Exact halves round up, with no floating-point ties.
pub fn format_mbps(bytes_per_sec: u64) -> String {
    let bits = u128::from(bytes_per_sec) * 8;
    const MILLION: u128 = 1_000_000;
    if bits >= MILLION * 10 { return format!("{}", (bits + 500_000) / MILLION); }
    let tenths = (bits * 10 + 500_000) / MILLION;
    let (whole, fraction) = (tenths / 10, tenths % 10);
    if fraction == 0 { format!("{whole}") } else { format!("{whole}.{fraction}") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_values_stay_in_bytes() {
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(999), "999 B");
        assert_eq!(format_bytes(1000), "1000 B");
    }

    #[test]
    fn each_binary_unit_starts_at_1024() {
        assert_eq!(format_bytes(1024), "1 KiB");
        assert_eq!(format_bytes(1024 * 1024), "1 MiB");
        assert_eq!(format_bytes(1024 * 1024 * 1024), "1 GiB");
    }

    #[test]
    fn one_decimal_below_ten_and_whole_numbers_above() {
        assert_eq!(format_bytes((1.2 * 1024.0 * 1024.0_f64).round() as u64), "1.2 MiB");
        assert_eq!(format_bytes(340 * 1024), "340 KiB");
    }

    #[test]
    fn mbps_is_whole_from_ten() {
        assert_eq!(format_mbps(5_000_000), "40");
        assert_eq!(format_mbps(1_250_000), "10");
    }

    #[test]
    fn mbps_has_one_decimal_below_ten_dropping_a_trailing_zero() {
        assert_eq!(format_mbps(425_000), "3.4");
        assert_eq!(format_mbps(125_000), "1");
    }

    #[test]
    fn zero_is_zero() { assert_eq!(format_mbps(0), "0"); }

    #[test]
    fn decimal_ties_round_up() {
        assert_eq!(format_mbps(18_750), "0.2");
        assert_eq!(format_mbps(118_750), "1");
        assert_eq!(format_mbps(1_243_750), "10");
        assert_eq!(format_mbps(50_000), "0.4");
        assert_eq!(format_mbps(u64::MAX), "147573952589676");
    }
}
