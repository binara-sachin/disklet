//! Pure text formatting and parsing helpers.

use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

/// Formats a byte count with decimal units in at most 8 characters.
pub fn human_size(bytes: u64) -> String {
    if bytes < 1000 {
        return format!("{bytes} B");
    }
    let bytes = u128::from(bytes);
    let rounded = |unit: u128| (bytes + unit / 2) / unit;
    for (unit, name) in [(1_000, "kB"), (1_000_000, "MB")] {
        let value = rounded(unit);
        if value < 1000 {
            return format!("{value} {name}");
        }
    }
    let mut unit: u128 = 1_000_000_000;
    for name in ["GB", "TB", "PB"] {
        let tenths = rounded(unit / 10);
        if tenths < 10_000 {
            return format!("{}.{} {name}", tenths / 10, tenths % 10);
        }
        unit *= 1000;
    }
    let tenths = rounded(unit / 10);
    format!("{}.{} EB", tenths / 10, tenths % 10)
}

/// Formats a count with thousands separators.
pub fn human_count(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// Formats a per-second rate compactly.
pub fn human_rate(per_sec: f64) -> String {
    let rate = per_sec.max(0.0);
    if rate.round() < 1000.0 {
        format!("{rate:.0}")
    } else if (rate / 1e3).round() < 1000.0 {
        format!("{:.0}k", rate / 1e3)
    } else {
        format!("{:.1}M", rate / 1e6)
    }
}

/// Describes how long before `now` the time `then` was.
pub fn age(now: i64, then: i64) -> String {
    if then <= 0 {
        return "--".to_string();
    }
    match now.saturating_sub(then) / 86_400 {
        days if days < 1 => "today".to_string(),
        days if days < 14 => format!("{days} d"),
        days if days < 60 => format!("{} wk", days / 7),
        days if days < 730 => format!("{} mo", days / 30),
        days => format!("{} y", days / 365),
    }
}

/// Parses sizes such as `100MB`, `1.5GB`, `500k` or `1024`.
pub fn parse_size(s: &str) -> Result<u64, String> {
    let invalid = || format!("invalid size '{s}' (try 100MB, 1.5GB or 500k)");
    let lower = s.trim().to_ascii_lowercase();
    let body = lower.strip_suffix('b').unwrap_or(&lower);
    let (number, unit) = match body.chars().last() {
        Some('k') => (&body[..body.len() - 1], 1e3),
        Some('m') => (&body[..body.len() - 1], 1e6),
        Some('g') => (&body[..body.len() - 1], 1e9),
        Some('t') => (&body[..body.len() - 1], 1e12),
        _ => (body, 1.0),
    };
    let value: f64 = number.trim_end().parse().map_err(|_| invalid())?;
    let bytes = value * unit;
    if !bytes.is_finite() || bytes < 0.0 || bytes >= u64::MAX as f64 {
        return Err(invalid());
    }
    Ok(bytes.round() as u64)
}

/// The longest prefix of `chars` that fits in `width` columns.
fn take_width(chars: impl Iterator<Item = char>, width: usize) -> Vec<char> {
    let mut used = 0;
    chars
        .take_while(|c| {
            used += c.width().unwrap_or(0);
            used <= width
        })
        .collect()
}

/// Shortens a string to `width` columns, keeping both ends around one `…`.
pub fn truncate_middle(s: &str, width: usize) -> String {
    if s.width() <= width {
        return s.to_string();
    }
    if width == 0 {
        return String::new();
    }
    let budget = width - 1;
    let head = take_width(s.chars(), budget.div_ceil(2));
    let tail = take_width(s.chars().rev(), budget / 2);
    let mut out: String = head.into_iter().collect();
    out.push('…');
    out.extend(tail.into_iter().rev());
    out
}

/// Shortens `project/leaf` names by cutting the project and keeping the leaf whole.
pub fn truncate_keep_leaf(s: &str, width: usize) -> String {
    if s.width() <= width {
        return s.to_string();
    }
    if let Some(slash) = s.rfind('/') {
        let (prefix, leaf) = s.split_at(slash);
        // One column is needed for the ellipsis.
        if let Some(room) = width.checked_sub(leaf.width() + 1) {
            let mut out: String = take_width(prefix.chars(), room).into_iter().collect();
            out.push('…');
            out.push_str(leaf);
            return out;
        }
    }
    truncate_middle(s, width)
}

/// Renders a horizontal eighth-block bar exactly `cells` columns wide.
pub fn bar(fraction: f64, cells: usize) -> String {
    const PARTIAL: [char; 7] = ['▏', '▎', '▍', '▌', '▋', '▊', '▉'];
    let fraction = if fraction.is_nan() {
        0.0
    } else {
        fraction.clamp(0.0, 1.0)
    };
    let eighths = (fraction * cells as f64 * 8.0).round() as usize;
    let mut out = "█".repeat(eighths / 8);
    if eighths % 8 > 0 {
        out.push(PARTIAL[eighths % 8 - 1]);
    }
    let filled = eighths.div_ceil(8);
    out.extend(std::iter::repeat(' ').take(cells.saturating_sub(filled)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes() {
        for (bytes, text) in [
            (0, "0 B"),
            (999, "999 B"),
            (1000, "1 kB"),
            (48_000_000, "48 MB"),
            (612_400_000, "612 MB"),
            (999_499_999, "999 MB"),
            (999_500_000, "1.0 GB"),
            (23_400_000_000, "23.4 GB"),
            (999_960_000_000, "1.0 TB"),
            (1_200_000_000_000, "1.2 TB"),
        ] {
            assert_eq!(human_size(bytes), text);
        }
        assert!(human_size(u64::MAX).len() <= 8);
    }

    #[test]
    fn counts_rates_and_ages() {
        assert_eq!(human_count(0), "0");
        assert_eq!(human_count(2_304_118), "2,304,118");
        assert_eq!(human_count(100_000), "100,000");
        assert_eq!(human_rate(950.0), "950");
        assert_eq!(human_rate(416_000.0), "416k");
        assert_eq!(human_rate(1_200_000.0), "1.2M");
        assert_eq!(human_rate(999_900.0), "1.0M");
        let day = 86_400;
        let now = 2000 * day;
        for (days, text) in [
            (0, "today"),
            (6, "6 d"),
            (13, "13 d"),
            (35, "5 wk"),
            (90, "3 mo"),
            (730, "2 y"),
        ] {
            assert_eq!(age(now, now - days * day), text);
        }
        assert_eq!(age(now, 0), "--");
    }

    #[test]
    fn size_parsing() {
        assert_eq!(parse_size("100MB"), Ok(100_000_000));
        assert_eq!(parse_size("1.5gb"), Ok(1_500_000_000));
        assert_eq!(parse_size("500k"), Ok(500_000));
        assert_eq!(parse_size("1024"), Ok(1024));
        assert_eq!(parse_size("10B"), Ok(10));
        for bad in ["", "MB", "-1", "abc", "1x", "inf"] {
            assert!(parse_size(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn truncation() {
        assert_eq!(truncate_middle("abcdefgh", 5), "ab…gh");
        assert_eq!(truncate_middle("abc", 5), "abc");
        assert_eq!(truncate_middle("abc", 0), "");
        assert!(truncate_middle("日本語日本語", 6).width() <= 6);
        assert_eq!(
            truncate_keep_leaf("webshop-frontend/node_modules", 19),
            "websh…/node_modules"
        );
        assert_eq!(truncate_keep_leaf("abcdefgh", 5), "ab…gh");
        assert_eq!(truncate_keep_leaf("a/abcdefgh", 5).width(), 5);
    }

    #[test]
    fn bars() {
        assert_eq!(bar(0.0, 4), "    ");
        assert_eq!(bar(1.0, 4), "████");
        assert_eq!(bar(0.5, 3), "█▌ ");
        assert_eq!(bar(0.001, 4), "    ");
        assert_eq!(bar(f64::NAN, 2), "  ");
        assert_eq!(bar(7.0, 2), "██");
    }
}
