//! Menulis angka dengan cara yang biasa dibaca orang Indonesia (koma desimal, titik ribuan).

/// Ukuran dalam satuan yang sama dengan Finder: 1 KB = 1000 byte.
pub fn bytes(n: u64) -> String {
    let (value, unit) = bytes_parts(n);
    format!("{value} {unit}")
}

/// Sama seperti [`bytes`], tetapi angka dan satuannya terpisah untuk ditampilkan dengan ukuran beda.
pub fn bytes_parts(n: u64) -> (String, &'static str) {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = n as f64;
    let mut unit = 0;
    // 999.95 dipakai supaya "1000,0 MB" tidak pernah muncul.
    while value >= 999.95 && unit < UNITS.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }
    let text = if unit < 2 || value >= 99.95 { format!("{value:.0}") } else { format!("{value:.1}") };
    let text = text.strip_suffix(".0").map(str::to_owned).unwrap_or(text);
    (text.replace('.', ","), UNITS[unit])
}

pub fn count(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push('.');
        }
        out.push(c);
    }
    out
}

/// "hari ini", "3 minggu lalu", "2 tahun lalu".
pub fn ago(then: i64, now: i64) -> String {
    let days = (now - then).max(0) / 86_400;
    match days {
        0 => "hari ini".into(),
        1 => "kemarin".into(),
        2..=13 => format!("{days} hari lalu"),
        14..=59 => format!("{} minggu lalu", days / 7),
        60..=729 => format!("{} bulan lalu", days / 30),
        _ => format!("{} tahun lalu", days / 365),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ukuran() {
        assert_eq!(bytes(0), "0 B");
        assert_eq!(bytes(999), "999 B");
        assert_eq!(bytes(1_500), "2 KB");
        assert_eq!(bytes(12_400_000_000), "12,4 GB");
        assert_eq!(bytes(12_000_000_000), "12 GB");
        assert_eq!(bytes(245_100_000_000), "245 GB");
        assert_eq!(bytes(999_990_000), "1 GB");
        assert_eq!(bytes(2_000_000_000_000), "2 TB");
    }

    #[test]
    fn jumlah() {
        assert_eq!(count(7), "7");
        assert_eq!(count(1_234_567), "1.234.567");
        assert_eq!(count(100_000), "100.000");
    }

    #[test]
    fn waktu() {
        let now = 1_000 * 86_400;
        assert_eq!(ago(now - 10, now), "hari ini");
        assert_eq!(ago(now + 99_999, now), "hari ini");
        assert_eq!(ago(now - 86_400 * 30, now), "4 minggu lalu");
        assert_eq!(ago(now - 86_400 * 200, now), "6 bulan lalu");
        assert_eq!(ago(now - 86_400 * 800, now), "2 tahun lalu");
    }
}
