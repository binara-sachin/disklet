//! Pure text formatting and parsing helpers.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

/// A file name made safe to draw or print: control characters and invisible
/// direction or zero-width marks become `?`.
pub fn display_name(name: &OsStr) -> String {
    name.to_string_lossy()
        .chars()
        .map(|c| match c {
            '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2066}'..='\u{2069}'
            | '\u{FEFF}'
            | '\u{061C}'
            | '\u{180E}'
            | '\u{2028}'..='\u{2029}'
            | '\u{2060}'..='\u{2064}'
            | '\u{FFF9}'..='\u{FFFB}'
            | '\u{E0000}'..='\u{E007F}' => '?',
            c if c.is_control() => '?',
            c => c,
        })
        .collect()
}

/// [`display_name`] for a whole path.
pub fn display_path(path: &Path) -> String {
    if cfg!(windows) {
        display_name(strip_verbatim(path.to_path_buf()).as_os_str())
    } else {
        display_name(path.as_os_str())
    }
}

/// Turns `\\?\C:\...` into `C:\...`, which the Windows trash understands.
pub fn strip_verbatim(path: PathBuf) -> PathBuf {
    if let Some(rest) = path.to_str().and_then(|p| p.strip_prefix(r"\\?\")) {
        if matches!(rest.as_bytes(), [drive, b':', b'\\', ..] if drive.is_ascii_alphabetic()) {
            return PathBuf::from(rest);
        }
    }
    path
}

/// `1 item`, `5 items`.
pub fn items_text(count: usize) -> String {
    let noun = if count == 1 { "item" } else { "items" };
    format!("{} {noun}", human_count(count as u64))
}

/// `1 file`, `5 files`.
pub fn files_text(count: u64) -> String {
    let noun = if count == 1 { "file" } else { "files" };
    format!("{} {noun}", human_count(count))
}

/// Formats a byte count with decimal units in at most 7 characters: one decimal
/// below 100 GB, none from there to the next unit.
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
        if tenths < 1_000 {
            return format!("{}.{} {name}", tenths / 10, tenths % 10);
        }
        let whole = rounded(unit);
        if whole < 1000 {
            return format!("{whole} {name}");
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
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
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
        // The leaf alone is too long; the slash stays to show there is a parent.
        if let Some(room) = width.checked_sub(2) {
            return format!("…/{}", truncate_middle(&leaf[1..], room));
        }
    }
    truncate_middle(s, width)
}

/// Like [`truncate_keep_leaf`], but keeps the first three characters of the
/// parent, to tell apart names that would otherwise be cut to the same text.
pub fn truncate_keep_parent_start(s: &str, width: usize) -> String {
    if s.width() <= width {
        return s.to_string();
    }
    if let Some((parent, leaf)) = s.rsplit_once('/') {
        let start: String = parent.chars().take(3).collect();
        // The start, then `…/`.
        if let Some(room) = width.checked_sub(start.width() + 2).filter(|&r| r > 0) {
            return format!("{start}…/{}", truncate_middle(leaf, room));
        }
    }
    truncate_keep_leaf(s, width)
}

/// Shortens a folder path by dropping folders from the left, as in `…/Archive/old`.
pub fn truncate_keep_end(s: &str, width: usize) -> String {
    if s.width() <= width {
        return s.to_string();
    }
    s.match_indices('/')
        .map(|(slash, _)| &s[slash..])
        // One column is needed for the ellipsis.
        .find(|end| end.width() < width)
        .map_or_else(|| truncate_keep_leaf(s, width), |end| format!("…{end}"))
}

/// Renders a half-height bar exactly `cells` columns wide, in half cells. Bars on
/// neighbouring rows do not touch.
pub fn half_bar(fraction: f64, cells: usize) -> String {
    let fraction = if fraction.is_nan() {
        0.0
    } else {
        fraction.clamp(0.0, 1.0)
    };
    let halves = (fraction * cells as f64 * 2.0).round() as usize;
    let mut out = "▄".repeat(halves / 2);
    if !halves.is_multiple_of(2) {
        out.push('▖');
    }
    out.extend(std::iter::repeat_n(' ', cells - halves.div_ceil(2)));
    out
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
    if !eighths.is_multiple_of(8) {
        out.push(PARTIAL[eighths % 8 - 1]);
    }
    let filled = eighths.div_ceil(8);
    out.extend(std::iter::repeat_n(' ', cells.saturating_sub(filled)));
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
        assert_eq!(truncate_keep_leaf("a/abcdefgh", 5), "…/a…h");
        assert_eq!(truncate_keep_leaf("parent/leaf", 6), "…/leaf");
    }

    #[test]
    fn truncation_keeping_the_parent_start() {
        let cut = truncate_keep_parent_start;
        assert_eq!(
            cut("Downloads/photos-backup.zip", 23),
            "Dow…/photos-backup.zip"
        );
        assert_eq!(cut("Documents/photos-backup.zip", 12), "Doc…/pho…zip");
        assert_eq!(cut("a/b", 10), "a/b");
        assert_eq!(cut("abcdefgh", 5), "ab…gh");
        assert!(cut("Downloads/photos.zip", 4).width() <= 4);
    }

    #[test]
    fn names_are_made_safe() {
        let name = OsStr::new("a\u{1b}b\nc\u{202E}d\u{9b}e");
        assert_eq!(display_name(name), "a?b?c?d?e");
        for hidden in [
            '\u{061C}',
            '\u{180E}',
            '\u{2028}',
            '\u{2029}',
            '\u{2060}',
            '\u{2064}',
            '\u{FFF9}',
            '\u{FFFB}',
            '\u{E0000}',
            '\u{E007F}',
        ] {
            let name = format!("a{hidden}b");
            assert_eq!(display_name(OsStr::new(&name)), "a?b", "{hidden:?}");
        }
        assert_eq!(display_path(Path::new("x/\u{202E}y")), "x/?y");
        assert_eq!(items_text(1), "1 item");
    }

    #[test]
    fn verbatim_prefix_is_stripped_only_from_drive_paths() {
        let strip = |p: &str| strip_verbatim(PathBuf::from(p));
        assert_eq!(strip(r"\\?\C:\a\b"), PathBuf::from(r"C:\a\b"));
        for kept in [r"\\?\UNC\server\share\a", r"\\?\Volume{1}\a", r"C:\a", "/a"] {
            assert_eq!(strip(kept), PathBuf::from(kept));
        }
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
