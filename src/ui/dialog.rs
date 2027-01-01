//! The review, progress, result and help boxes.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};

use crate::app::{App, Review};
use crate::delete::{Method, Outcome, PlanItem, Report};
use crate::fmt::{files_text, human_count, human_size, items_text, truncate_middle};

use super::{
    badge, bold, fg, pad, pad_left, plain, put, root_name, spans, tilde, width_of, wrap, Layout,
};

const WIDTH: u16 = 78;

type Line = Vec<(String, Style)>;

fn line(text: impl Into<String>, style: Style) -> Line {
    vec![(text.into(), style)]
}

fn blank() -> Line {
    Vec::new()
}

/// Draws a titled box over the screen and fills it with `lines`.
fn boxed(buf: &mut Buffer, rect: Rect, title: &str, lines: &[Line], double: bool, edge: Style) {
    let [tl, tr, bl, br, h, v] = if double {
        ["╔", "╗", "╚", "╝", "═", "║"]
    } else {
        ["┌", "┐", "└", "┘", "─", "│"]
    };
    let inner = rect.width.saturating_sub(2);
    let right = rect.x + rect.width - 1;
    let bottom = rect.y + rect.height - 1;
    let space = " ".repeat(usize::from(inner));
    let rule = h.repeat(usize::from(inner));
    // A wide character just left of the box would cover its border.
    if rect.x > 0 {
        for y in rect.y..=bottom {
            if width_of(buf[(rect.x - 1, y)].symbol()) > 1 {
                buf[(rect.x - 1, y)].set_symbol(" ");
            }
        }
    }
    for y in rect.y + 1..bottom {
        put(buf, rect.x, y, 1, v, edge);
        // Resetting clears the dimming of what lies below.
        for x in rect.x + 1..right {
            buf[(x, y)].reset();
        }
        put(buf, rect.x + 1, y, inner, &space, plain());
        put(buf, right, y, 1, v, edge);
    }
    for (y, ends) in [(rect.y, [tl, tr]), (bottom, [bl, br])] {
        for x in rect.x..=right {
            buf[(x, y)].reset();
        }
        put(buf, rect.x, y, 1, ends[0], edge);
        put(buf, rect.x + 1, y, inner, &rule, edge);
        put(buf, right, y, 1, ends[1], edge);
    }
    if !title.is_empty() {
        put(
            buf,
            rect.x + 2,
            rect.y,
            inner.saturating_sub(2),
            &format!(" {title} "),
            edge.patch(bold()),
        );
    }
    for (i, pieces) in lines.iter().enumerate() {
        let y = rect.y + 1 + i as u16;
        if y >= bottom {
            break;
        }
        let pieces: Vec<(&str, Style)> = pieces.iter().map(|(t, s)| (t.as_str(), *s)).collect();
        spans(buf, rect.x + 1, y, inner, &pieces);
    }
}

/// A box of the standard width, centred.
fn centred(layout: Layout, width: u16, rows: usize) -> Rect {
    let width = width.min(layout.width);
    let height = (rows as u16 + 2).min(layout.height - 2);
    Rect::new(
        (layout.width - width) / 2,
        (layout.height - height) / 2,
        width,
        height,
    )
}

/// A file count for a right-aligned column, where the nouns line up.
fn files_cell(count: u64) -> String {
    let space = if count == 1 { " " } else { "" };
    format!("{}{space}", files_text(count))
}

/// A line standing for the items not listed.
fn hidden_line(size: u64, text: String) -> Line {
    line(
        format!("  {}   … {text}", pad_left(&human_size(size), 8)),
        plain(),
    )
}

/// Draws the review; returns how far its list can be scrolled.
pub(super) fn confirm(buf: &mut Buffer, app: &App, layout: Layout, review: &Review) -> usize {
    let dry = app.config.dry_run;
    let permanent = review.permanent;
    let plan = &review.plan;
    let count = items_text(plan.items.len());
    let title = match (dry, permanent) {
        (false, false) => format!("Move {count} to Trash"),
        (false, true) => format!("Delete {count} permanently"),
        (true, false) => format!("Would remove {count} (Move to Trash)"),
        (true, true) => format!("Would remove {count} (Delete permanently)"),
    };
    let red = fg(Color::Red);
    let warning = fg(Color::Yellow).patch(bold());
    let inner = usize::from(WIDTH.min(layout.width).saturating_sub(2));
    // The file counts and the total share one column, as wide as they need.
    let files_width = plan
        .items
        .iter()
        .map(|item| item.files)
        .chain([plan.total_files()])
        .map(|files| usize::from(width_of(&files_cell(files))))
        .max()
        .unwrap_or(0)
        + 1;
    // Margins, the size and the gap after it take the rest.
    let path_width = inner.saturating_sub(15 + files_width);

    // Everything below the list of items.
    let mut tail: Vec<Line> = Vec::new();
    let freed = match (dry, permanent) {
        (true, _) => "would be freed",
        (false, false) => "will be freed",
        (false, true) => "freed immediately",
    };
    tail.push(line(
        format!("  {}{}{}", "─".repeat(8), " ".repeat(51), "─".repeat(13)),
        plain(),
    ));
    tail.push(line(
        format!(
            "  {}   {}{}",
            pad_left(&human_size(plan.total_size()), 8),
            pad(freed, path_width),
            pad_left(&files_cell(plan.total_files()), files_width)
        ),
        bold(),
    ));
    tail.push(blank());
    if permanent {
        let text = if dry {
            "In a real run this could not be undone: items would not go to the Trash."
        } else {
            "This cannot be undone. These items will not go to the Trash."
        };
        for (i, part) in wrap(text, inner.saturating_sub(9)).iter().enumerate() {
            let mark = if i == 0 { "!!" } else { "  " };
            tail.push(line(format!("   {mark}   {part}"), red.patch(bold())));
        }
        tail.push(blank());
    } else if dry {
        tail.push(line(
            "  In a real run these items would go to the Trash. The space is",
            plain(),
        ));
        tail.push(line("  released when the Trash is emptied.", plain()));
        tail.push(blank());
    } else {
        tail.push(line(
            "  Items go to the Trash and can be recovered from there.",
            plain(),
        ));
        tail.push(line(
            "  The space is released when the Trash is emptied.",
            plain(),
        ));
        tail.push(blank());
    }

    let unfinished = app.unfinished_marks();
    if unfinished > 0 {
        tail.push(line(
            format!(
                "  Still scanning {unfinished} of the marked items. Wait for the scan to finish."
            ),
            bold(),
        ));
    } else if review.refused > 0 {
        tail.push(line(
            format!(
                "  !!  {} can't be removed and will be skipped",
                items_text(review.refused)
            ),
            warning,
        ));
    } else if let Some(name) = app.fully_marked_group() {
        let name = truncate_middle(&name, 28);
        tail.push(line(
            format!("  !!  All copies of {name} are marked. No copy will be kept."),
            warning,
        ));
    } else {
        let ok = fg(Color::Green).patch(bold());
        let root = truncate_middle(&root_name(app), 14);
        // The gaps narrow so that a long root name does not push the last check out.
        let gap = " ".repeat(
            usize::from(WIDTH - 3 - 57 - width_of(&root).min(14))
                .div_euclid(2)
                .min(5),
        );
        let inside = format!(" all inside {root}");
        tail.push(vec![
            ("  ".into(), plain()),
            ("ok".into(), ok),
            (inside, plain()),
            (gap.clone(), plain()),
            ("ok".into(), ok),
            (" none protected".into(), plain()),
            (gap.clone(), plain()),
            ("ok".into(), ok),
            (" symlinks not followed".into(), plain()),
        ]);
    }
    tail.push(blank());

    let mut lines = vec![blank()];
    if dry {
        lines.push(vec![
            ("  ".into(), plain()),
            (" DRY RUN ".into(), badge()),
            (
                "  Nothing will be removed. You get a report instead.".into(),
                plain(),
            ),
        ]);
        lines.push(blank());
    }

    // Borders take two rows and the box keeps one row clear above and below.
    let keys_height = if permanent { 4 } else { 2 };
    let room = usize::from(layout.height)
        .saturating_sub(4 + lines.len() + tail.len() + keys_height)
        .max(3);
    let total = plan.items.len();
    // At the end of the list, one of the rows says what is above.
    let max_scroll = if total > room { total - (room - 1) } else { 0 };
    let start = review.scroll.min(max_scroll);
    let rows = room - usize::from(start > 0);
    let shown = if total - start > rows {
        rows - 1
    } else {
        total - start
    };
    let size_of = |items: &[PlanItem]| items.iter().map(|i| i.size).sum();
    if start > 0 {
        let text = format!("{} above", human_count(start as u64));
        lines.push(hidden_line(size_of(&plan.items[..start]), text));
    }
    for item in &plan.items[start..start + shown] {
        let path = truncate_middle(&tilde(app, &item.path), path_width.saturating_sub(1));
        lines.push(line(
            format!(
                "  {}   {}{}",
                pad_left(&human_size(item.size), 8),
                pad(&path, path_width),
                pad_left(&files_cell(item.files), files_width)
            ),
            plain(),
        ));
    }
    if start + shown < total {
        let rest = &plan.items[start + shown..];
        let text = format!("and {} more", human_count(rest.len() as u64));
        lines.push(hidden_line(size_of(rest), text));
    }

    if permanent {
        tail.push(vec![
            ("  Type ".into(), plain()),
            ("delete".into(), red.patch(bold())),
            (" to confirm:  ".into(), plain()),
            (format!("{}_", review.typed), red.patch(bold())),
        ]);
        tail.push(line(
            "  enter works once the word is complete. All other keys are off.",
            plain(),
        ));
        tail.push(blank());
        let mut keys = vec![
            ("  esc".into(), bold()),
            (" cancel     ".into(), plain()),
            (
                format!("Dry run is {}.", if dry { "on" } else { "off" }),
                plain(),
            ),
        ];
        if max_scroll > 0 {
            keys.extend([("     ↑↓".into(), bold()), (" scroll".into(), plain())]);
        }
        tail.push(keys);
    } else {
        let run = if dry {
            "Run dry run  "
        } else {
            "Move to Trash"
        };
        // The gaps close up to make room for the scroll keys.
        let gap = " ".repeat(if max_scroll > 0 { 3 } else { 7 });
        let mut keys = vec![
            ("   enter".into(), bold()),
            (format!("   {run}{gap}"), plain()),
            ("D".into(), bold()),
            (format!("  Delete permanently…{gap}"), plain()),
            ("esc".into(), bold()),
            ("  Cancel".into(), plain()),
        ];
        if max_scroll > 0 {
            keys.extend([("   ↑↓".into(), bold()), ("  scroll".into(), plain())]);
        }
        tail.push(keys);
        tail.push(line(
            if dry {
                "  Dry run is on. Press n to turn it off."
            } else {
                "  Dry run is off. Press n to turn it on."
            },
            plain(),
        ));
    }
    lines.extend(tail);
    lines.push(blank());

    let rect = centred(layout, WIDTH, lines.len());
    let edge = if permanent { red } else { plain() };
    boxed(buf, rect, &title, &lines, permanent, edge);
    max_scroll
}

pub(super) fn removing(buf: &mut Buffer, layout: Layout, done: usize, total: usize, dry: bool) {
    let verb = if dry { "Checking…" } else { "Removing…" };
    let lines = [
        blank(),
        line(format!("   {verb}  {done} of {total}"), bold()),
        blank(),
    ];
    boxed(
        buf,
        centred(layout, 40, lines.len()),
        "",
        &lines,
        false,
        plain(),
    );
}

pub(super) fn result(buf: &mut Buffer, app: &App, layout: Layout, report: &Report) {
    let count = report.removed_count();
    let items = items_text(count);
    let size = human_size(report.freed_bytes());
    let (title, freed) = match (report.dry_run, report.method) {
        (false, Method::Trash) => (
            format!("Moved {items} to the Trash"),
            format!("{size} will be released when the Trash is emptied"),
        ),
        (false, Method::Permanent) => (
            format!("Deleted {items} permanently"),
            format!("{size} freed"),
        ),
        (true, Method::Trash) => (
            format!("Dry run: {items} would be moved to the Trash"),
            format!("{size} would be freed"),
        ),
        (true, Method::Permanent) => (
            format!("Dry run: {items} would be deleted permanently"),
            format!("{size} would be freed"),
        ),
    };
    let mut lines = vec![
        blank(),
        line(format!("  {title}"), bold()),
        line(format!("  {freed}"), plain()),
    ];
    if report.dry_run {
        lines.push(line("  Nothing was removed.", bold()));
    }
    let failures: Vec<(String, String)> = report
        .results
        .iter()
        .filter_map(|r| {
            let reason = match &r.outcome {
                Outcome::Refused(refusal) => refusal.to_string(),
                Outcome::Failed(error) => error.clone(),
                Outcome::Removed | Outcome::WouldRemove => return None,
            };
            Some((tilde(app, &r.item.path), reason))
        })
        .collect();
    if !failures.is_empty() {
        lines.push(blank());
        for (path, reason) in failures.iter().take(5) {
            let text = format!("  {}: {reason}", truncate_middle(path, 40));
            lines.push(line(truncate_middle(&text, 76), fg(Color::Red)));
        }
        if failures.len() > 5 {
            lines.push(line(
                format!("  … and {} more", failures.len() - 5),
                fg(Color::Red),
            ));
        }
    }
    lines.push(blank());
    lines.push(line("  Press any key to close.", plain()));
    lines.push(blank());
    let widest = lines
        .iter()
        .map(|l| l.iter().map(|(t, _)| width_of(t)).sum::<u16>())
        .max()
        .unwrap_or(0);
    let width = (widest + 4).clamp(50, WIDTH);
    boxed(
        buf,
        centred(layout, width, lines.len()),
        "",
        &lines,
        false,
        plain(),
    );
}

/// A heading, or a key and what it does.
type Entry = (&'static str, &'static str);

/// An entry as drawn, after wrapping its description.
type Row = (&'static str, String);

const LEFT: &[Entry] = &[
    ("", "Move"),
    ("↑ ↓   k j", "Move in the column"),
    ("PgUp/PgDn", "Move a page"),
    ("→ l enter", "Open the row"),
    ("← h", "Back to the parent"),
    ("Home/End", "First / last row, or g G"),
    ("1-7", "Go to a view, 7 is Marked"),
    ("tab", "Next view"),
    ("", ""),
    ("", "Mark and remove"),
    ("space", "Mark or unmark the row"),
    ("x", "Review and delete"),
    ("u", "Unmark everything"),
    ("n", "Dry run on or off"),
    ("", ""),
    ("", "In the review"),
    ("enter", "Confirm: move to Trash"),
    ("D", "Choose permanent delete"),
    ("delete", "Type to delete permanently"),
    ("esc", "Cancel, nothing is removed"),
];

const RIGHT: &[Entry] = &[
    ("", "View"),
    ("/", "Filter by name or folder"),
    ("s", "Sort: size, name, last used"),
    ("o", "Reveal in file manager"),
    ("r", "Rescan this folder"),
    ("", ""),
    ("", "On screen"),
    ("[x]", "Marked"),
    ("-", "protected or unknown contents: can't be marked"),
    ("▸", "Can be opened"),
    ("+", "Still growing, scan running"),
    ("DRY RUN", "Nothing will be removed"),
    ("", ""),
    ("", "Disklet"),
    ("?", "Close this help"),
    ("q", "Quit, nothing is removed"),
];

pub(super) fn help(buf: &mut Buffer, layout: Layout) {
    let (key_left, key_right, right_at) = if layout.wide {
        (15, 12, 52)
    } else {
        (11, 11, 40)
    };
    // Down to the footer, over the status line.
    let rect = Rect::new(0, layout.top, layout.width, layout.height - 1 - layout.top);
    let inner = usize::from(rect.height.saturating_sub(2));
    // Blank lines between sections go first when the screen is short.
    let columns = [
        (LEFT, 3, key_left, right_at),
        (RIGHT, right_at + 1, key_right, layout.width - 1),
    ]
    .map(|(entries, x, key_width, end)| {
        let what_width = usize::from(end.saturating_sub(x)).saturating_sub(key_width);
        let mut rows: Vec<Row> = Vec::new();
        for &(key, what) in entries {
            if key.is_empty() {
                rows.push((key, what.to_string()));
                continue;
            }
            for (i, part) in wrap(what, what_width).into_iter().enumerate() {
                rows.push((if i == 0 { key } else { " " }, part));
            }
        }
        if rows.len() > inner {
            rows.retain(|(key, what)| !key.is_empty() || !what.is_empty());
        }
        (rows, x, key_width)
    });
    // A blank first line when there is room for it.
    let first = u16::from(columns.iter().all(|(rows, ..)| rows.len() < inner));
    boxed(buf, rect, "Help", &[], false, plain());
    for (rows, x, key_width) in columns {
        for (i, (key, what)) in rows.iter().enumerate() {
            let y = rect.y + 1 + first + i as u16;
            if y >= rect.y + rect.height - 1 {
                break;
            }
            let room = layout.width.saturating_sub(x + 1);
            if key.is_empty() {
                put(buf, x, y, room, what, bold());
            } else if *key == "DRY RUN" {
                let gap = " ".repeat(key_width - 9);
                spans(
                    buf,
                    x,
                    y,
                    room,
                    &[(" DRY RUN ", badge()), (&gap, plain()), (what, plain())],
                );
            } else {
                spans(
                    buf,
                    x,
                    y,
                    room,
                    &[(&pad(key, key_width), bold()), (what, plain())],
                );
            }
        }
    }
}
