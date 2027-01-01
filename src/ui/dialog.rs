//! The review, progress, result and help boxes.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};

use crate::app::App;
use crate::delete::{Method, Outcome, Report};
use crate::fmt::{human_count, human_size, truncate_middle};

use super::{
    badge, bold, fg, pad, pad_left, plain, put, root_name, spans, tilde, width_of, Layout,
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

fn files_text(count: u64) -> String {
    let noun = if count == 1 { "file " } else { "files" };
    format!("{} {noun}", human_count(count))
}

pub(super) fn confirm(
    buf: &mut Buffer,
    app: &App,
    layout: Layout,
    permanent: bool,
    typed: &str,
    refused: usize,
) {
    let dry = app.config.dry_run;
    let method = if permanent {
        Method::Permanent
    } else {
        Method::Trash
    };
    let plan = app.plan(method);
    let count = App::items_text(plan.items.len());
    let title = match (dry, permanent) {
        (false, false) => format!("Move {count} to Trash"),
        (false, true) => format!("Delete {count} permanently"),
        (true, false) => format!("Would remove {count} (Move to Trash)"),
        (true, true) => format!("Would remove {count} (Delete permanently)"),
    };
    let red = fg(Color::Red);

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
            pad(freed, 47),
            pad_left(&files_text(plan.total_files()), 14)
        ),
        bold(),
    ));
    tail.push(blank());
    if permanent {
        tail.push(line(
            "   !!   This cannot be undone. These items will not go to the Trash.",
            red.patch(bold()),
        ));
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
    } else if refused > 0 {
        tail.push(line(
            format!(
                "  !!  {} can't be removed and will be skipped",
                App::items_text(refused)
            ),
            fg(Color::Yellow).patch(bold()),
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

    if permanent {
        tail.push(vec![
            ("  Type ".into(), plain()),
            ("delete".into(), red.patch(bold())),
            (" to confirm:  ".into(), plain()),
            (format!("{typed}_"), red.patch(bold())),
        ]);
        tail.push(line(
            "  enter works once the word is complete. All other keys are off.",
            plain(),
        ));
        tail.push(blank());
        tail.push(vec![
            ("  esc".into(), bold()),
            (" cancel     ".into(), plain()),
            (
                format!("Dry run is {}.", if dry { "on" } else { "off" }),
                plain(),
            ),
        ]);
    } else {
        let run = if dry {
            "Run dry run  "
        } else {
            "Move to Trash"
        };
        tail.push(vec![
            ("   enter".into(), bold()),
            (format!("   {run}       "), plain()),
            ("D".into(), bold()),
            ("  Delete permanently…       ".into(), plain()),
            ("esc".into(), bold()),
            ("  Cancel".into(), plain()),
        ]);
        tail.push(line(
            if dry {
                "  Dry run is on. Press n to turn it off."
            } else {
                "  Dry run is off. Press n to turn it on."
            },
            plain(),
        ));
    }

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
    let room = usize::from(layout.height)
        .saturating_sub(4 + lines.len() + tail.len())
        .max(1);
    let shown = if plan.items.len() > room {
        room - 1
    } else {
        plan.items.len()
    };
    for item in &plan.items[..shown] {
        let path = truncate_middle(&tilde(app, &item.path), 46);
        lines.push(line(
            format!(
                "  {}   {}{}",
                pad_left(&human_size(item.size), 8),
                pad(&path, 47),
                pad_left(&files_text(item.files), 14)
            ),
            plain(),
        ));
    }
    if shown < plan.items.len() {
        let rest: u64 = plan.items[shown..].iter().map(|i| i.size).sum();
        lines.push(line(
            format!(
                "  {}   … and {} more",
                pad_left(&human_size(rest), 8),
                human_count((plan.items.len() - shown) as u64)
            ),
            plain(),
        ));
    }
    lines.extend(tail);
    lines.push(blank());

    let rect = centred(layout, WIDTH, lines.len());
    let edge = if permanent { red } else { plain() };
    boxed(buf, rect, &title, &lines, permanent, edge);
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
    let items = App::items_text(count);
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

const LEFT: &[Entry] = &[
    ("", "Move"),
    ("↑ ↓   k j", "Move in the column"),
    ("→ l enter", "Open the row"),
    ("← h", "Back to the parent"),
    ("g G", "First / last row"),
    ("1-7", "Go to a view, 7 is Marked"),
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
    ("/", "Filter this column by name"),
    ("s", "Sort: size, name, last used"),
    ("o", "Reveal in file manager"),
    ("r", "Rescan this folder"),
    ("", ""),
    ("", "On screen"),
    ("[x]", "Marked"),
    ("-", "Protected, can't be marked"),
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
        (9, 10, 40)
    };
    let rect = Rect::new(0, layout.top, layout.width, layout.bottom - layout.top + 1);
    // A blank first line when there is room for it.
    let first = u16::from(usize::from(rect.height) > LEFT.len() + 2);
    boxed(buf, rect, "Help", &[], false, plain());
    for (entries, x, key_width) in [(LEFT, 3, key_left), (RIGHT, right_at + 1, key_right)] {
        for (i, &(key, what)) in entries.iter().enumerate() {
            let y = rect.y + 1 + first + i as u16;
            if y >= rect.y + rect.height - 1 {
                break;
            }
            let room = layout.width.saturating_sub(x + 1);
            if key.is_empty() {
                put(buf, x, y, room, what, bold());
            } else if key == "DRY RUN" {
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
