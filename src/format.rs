//! Sizes as people read them.

/// `1536` as `1.5 KB`: powers of 1024, one decimal from KB up, as Finder's "binary" sizes read.
#[must_use]
pub fn bytes(n: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    if n < 1024 {
        return format!("{n} B");
    }
    let mut whole = n;
    let mut rest = 0_u64;
    let mut unit = 0_usize;
    while whole >= 1024 && unit < 4 {
        rest = whole % 1024;
        whole /= 1024;
        unit = unit.saturating_add(1);
    }
    let tenth = rest.saturating_mul(10) / 1024;
    format!("{whole}.{tenth} {}", UNITS.get(unit).copied().unwrap_or("TB"))
}

#[cfg(test)]
mod tests {
    use super::bytes;

    #[test]
    fn reads_in_binary_units() {
        assert_eq!(bytes(0), "0 B");
        assert_eq!(bytes(1023), "1023 B");
        assert_eq!(bytes(1536), "1.5 KB");
        assert_eq!(bytes(5 * 1024 * 1024 * 1024), "5.0 GB");
        assert_eq!(bytes(u64::MAX), "16777215.9 TB");
    }
}
