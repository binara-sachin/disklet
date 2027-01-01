//! Renders the app: header, columns, status line, footer and dialogs.

mod columns;
mod dialog;

use std::path::Path;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::Frame;
use unicode_width::UnicodeWidthStr;

use crate::app::{App, Dialog, Key, View};
use crate::fmt::{human_count, human_rate, human_size, truncate_middle};

const MIN_WIDTH: u16 = 80;
const MIN_HEIGHT: u16 = 24;

pub(crate) fn plain() -> Style {
    Style::new()
}

pub(crate) fn bold() -> Style {
    Style::new().add_modifier(Modifier::BOLD)
}

pub(crate) fn dim() -> Style {
    Style::new().add_modifier(Modifier::DIM)
}

pub(crate) fn reversed() -> Style {
    Style::new().add_modifier(Modifier::REVERSED)
}

pub(crate) fn fg(color: Color) -> Style {
    Style::new().fg(color)
}

/// The dry-run badge.
pub(crate) fn badge() -> Style {
    fg(Color::Yellow).add_modifier(Modifier::REVERSED | Modifier::BOLD)
}

/// Writes `text` at (`x`, `y`), clipped to `width` columns; returns the next column.
pub(crate) fn put(buf: &mut Buffer, x: u16, y: u16, width: u16, text: &str, style: Style) -> u16 {
    let area = buf.area;
    if y >= area.height || x >= area.width || width == 0 {
        return x;
    }
    let width = width.min(area.width - x);
    buf.set_stringn(x, y, text, usize::from(width), style).0
}

/// Writes consecutive styled pieces; returns the next column.
pub(crate) fn spans(buf: &mut Buffer, x: u16, y: u16, width: u16, pieces: &[(&str, Style)]) -> u16 {
    let end = x.saturating_add(width);
    pieces.iter().fold(x, |at, (text, style)| {
        put(buf, at, y, end.saturating_sub(at), text, *style)
    })
}

pub(crate) fn width_of(text: &str) -> u16 {
    u16::try_from(text.width()).unwrap_or(u16::MAX)
}

/// Pads `text` with spaces to `width` columns.
pub(crate) fn pad(text: &str, width: usize) -> String {
    let mut out = text.to_string();
    out.extend(std::iter::repeat(' ').take(width.saturating_sub(text.width())));
    out
}

/// Right-aligns `text` in `width` columns.
pub(crate) fn pad_left(text: &str, width: usize) -> String {
    let mut out = " ".repeat(width.saturating_sub(text.width()));
    out.push_str(text);
    out
}

/// Breaks text into lines of at most `width` columns at spaces.
pub(crate) fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split_whitespace() {
        let last = lines.last_mut().expect("at least one line");
        if !last.is_empty() && last.width() + 1 + word.width() > width {
            lines.push(word.to_string());
        } else {
            if !last.is_empty() {
                last.push(' ');
            }
            last.push_str(word);
        }
    }
    lines
}

/// A path with the home folder shown as `~`.
pub(crate) fn tilde(app: &App, path: &Path) -> String {
    let shown = match &app.config.home {
        Some(home) => match path.strip_prefix(home) {
            Ok(rest) if rest.as_os_str().is_empty() => "~".to_string(),
            Ok(rest) => format!("~{}{}", std::path::MAIN_SEPARATOR, rest.display()),
            Err(_) => path.display().to_string(),
        },
        None => path.display().to_string(),
    };
    shown
        .chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}

/// The buffer as plain text, one line per row with trailing spaces trimmed.
pub fn buffer_to_text(buffer: &Buffer) -> String {
    let area = buffer.area;
    let mut out = String::new();
    for y in area.top()..area.bottom() {
        let mut line = String::new();
        let mut skip = 0;
        for x in area.left()..area.right() {
            if skip > 0 {
                skip -= 1;
                continue;
            }
            let symbol = buffer[(x, y)].symbol();
            skip = symbol.width().saturating_sub(1);
            line.push_str(symbol);
        }
        out.push_str(line.trim_end());
        out.push('\n');
    }
    out
}

/// Where the three parts of the screen sit.
#[derive(Clone, Copy)]
pub(crate) struct Layout {
    pub width: u16,
    pub height: u16,
    pub wide: bool,
    /// The left column, in the wide layout.
    pub view: Rect,
    pub list: Rect,
    pub preview: Rect,
    /// Row of the columns' top border.
    pub top: u16,
    /// Row of the columns' bottom border.
    pub bottom: u16,
}

impl Layout {
    fn new(width: u16, height: u16) -> Layout {
        let wide = width >= 100;
        let top = 2;
        // Below the columns: status, a blank line when wide, footer.
        let bottom = height - if wide { 4 } else { 3 };
        let body = bottom - top - 1;
        let rect = |x, width| Rect::new(x, top + 1, width, body);
        let (view, list, preview) = if wide {
            let list = 36 + (width - 100) / 2;
            (
                rect(1, 26),
                rect(28, list),
                rect(29 + list, width - 30 - list),
            )
        } else {
            let list = 41 + (width - 80) / 2;
            (rect(0, 0), rect(1, list), rect(2 + list, width - 3 - list))
        };
        Layout {
            width,
            height,
            wide,
            view,
            list,
            preview,
            top,
            bottom,
        }
    }
}

/// Draws one frame.
pub fn draw(frame: &mut Frame, app: &mut App) {
    let area = frame.area();
    let buf = frame.buffer_mut();
    if area.width < MIN_WIDTH || area.height < MIN_HEIGHT {
        let text = format!(
            "Disklet needs at least {MIN_WIDTH} × {MIN_HEIGHT} (now {} × {})",
            area.width, area.height
        );
        let x = area.width.saturating_sub(width_of(&text)) / 2;
        put(buf, x, area.height / 2, area.width, &text, plain());
        return;
    }
    let layout = Layout::new(area.width, area.height);

    header(buf, app, layout);
    columns::draw(buf, app, layout);
    status(buf, app, layout);

    if app.dialog.is_some() || app.help {
        for y in 0..layout.height - 1 {
            for x in 0..layout.width {
                buf[(x, y)].modifier.insert(Modifier::DIM);
            }
        }
        dry_run_badge(buf, app, layout);
    }
    footer(buf, app, layout);
    match &app.dialog {
        Some(Dialog::Confirm {
            permanent,
            typed,
            refused,
        }) => dialog::confirm(buf, app, layout, *permanent, typed, *refused),
        Some(Dialog::Removing {
            done,
            total,
            dry_run,
            ..
        }) => dialog::removing(buf, layout, *done, *total, *dry_run),
        Some(Dialog::Result(report)) => dialog::result(buf, app, layout, report),
        None if app.help => dialog::help(buf, layout),
        None => {}
    }
}

fn dry_run_badge(buf: &mut Buffer, app: &App, layout: Layout) {
    if app.config.dry_run {
        put(buf, layout.width - 9, 0, 9, " DRY RUN ", badge());
    }
}

/// `~` for the home folder, else the root path.
pub(crate) fn root_name(app: &App) -> String {
    tilde(app, app.tree.root_path())
}

fn header(buf: &mut Buffer, app: &App, layout: Layout) {
    let width = layout.width;
    let root = app.tree.node(app.tree.root());
    let elapsed = app.elapsed().as_secs_f64();
    let files = human_count(root.files);
    let size = human_size(root.size);
    let right = if app.scanning() {
        let rate = human_rate(root.files as f64 / elapsed.max(0.001));
        format!("scanning  {files} files  {size}  {rate} files/s  {elapsed:.1}s")
    } else {
        format!("{files} files  {size}  scanned in {elapsed:.1}s")
    };
    let reserved = if app.config.dry_run { 11 } else { 0 };
    let right_x = width.saturating_sub(width_of(&right) + reserved);
    let name = truncate_middle(&root_name(app), usize::from(right_x.saturating_sub(11)));
    spans(
        buf,
        1,
        0,
        right_x.saturating_sub(1),
        &[("disklet", bold()), ("  ", plain()), (&name, plain())],
    );
    put(buf, right_x, 0, width - right_x, &right, plain());
    dry_run_badge(buf, app, layout);

    if layout.wide {
        breadcrumb(buf, app, layout);
    } else {
        switcher(buf, app, layout);
    }
}

fn breadcrumb(buf: &mut Buffer, app: &App, layout: Layout) {
    let width = layout.width;
    let mut parts = vec![match app.view {
        View::Folders => root_name(app),
        view => view.title().to_string(),
    }];
    parts.extend(app.stack.iter().map(|&key| columns::level_name(app, key)));
    if let Some(row) = app.current() {
        parts.push(row.label.clone());
    }
    let crumbs = parts.join(" ▸ ");

    let right = match (app.scanning(), app.reading) {
        (true, Some(id)) => {
            let path = tilde(app, &app.tree.path(id));
            let room = usize::from(width / 2 + 8);
            format!("reading {}", truncate_middle(&path, room))
        }
        _ if app.view == View::Folders => format!("sorted by {}", app.sort.label()),
        _ => format!(
            "{}  sorted by {}",
            App::items_text(app.rows.len()),
            app.sort.label()
        ),
    };
    let right_x = width.saturating_sub(width_of(&right));
    let room = usize::from(right_x.saturating_sub(3));
    put(
        buf,
        1,
        1,
        width - 1,
        &truncate_middle(&crumbs, room),
        plain(),
    );
    put(buf, right_x, 1, width - right_x, &right, dim());
}

/// The one-line view list of the narrow layout.
fn switcher(buf: &mut Buffer, app: &App, layout: Layout) {
    let mut x = 1;
    for (i, view) in View::ALL.into_iter().enumerate() {
        let number = i + 1;
        let count = app.marks.len();
        let marked = view == View::Marked && count > 0;
        if view == app.view {
            let size = columns::view_size(app, view);
            let mut name = format!("{number} {}", view.short());
            let size = size.trim();
            if !size.is_empty() && size != "--" && size != "none" {
                name = format!("{name} {size}");
            }
            x = put(buf, x, 1, layout.width - x, &format!("[{name}]"), bold());
        } else {
            let mut name = format!("{number} {}", view.short());
            if marked {
                name = format!("{name} {count}");
            }
            let style = if marked {
                fg(Color::Yellow).add_modifier(Modifier::BOLD)
            } else {
                plain()
            };
            x = put(buf, x, 1, layout.width.saturating_sub(x), &name, style);
        }
        x += 2;
        if x >= layout.width {
            break;
        }
    }
}

fn status(buf: &mut Buffer, app: &App, layout: Layout) {
    let y = layout.bottom + 1;
    let room = layout.width - 2;
    let filter = (app.filtering || !app.filter.is_empty()).then(|| {
        let cursor = if app.filtering { "_" } else { "" };
        format!("filter: {}{cursor}", app.filter)
    });

    if let Some(message) = &app.message {
        put(
            buf,
            1,
            y,
            room,
            &truncate_middle(message, usize::from(room)),
            bold(),
        );
    } else if let Some(filter) = filter {
        put(buf, 1, y, room, &filter, plain());
    } else if let Some(name) = app.fully_marked_group() {
        let text = format!("All copies of {name} are marked; none will be kept.");
        put(
            buf,
            1,
            y,
            room,
            &text,
            fg(Color::Yellow).add_modifier(Modifier::BOLD),
        );
    } else if app.marks.is_empty() {
        let (long, short) = if app.scanning() {
            (
                "Nothing marked. Press space on any row, even while the scan is running.",
                "Nothing marked. Press space on any row.",
            )
        } else {
            (
                "Nothing marked. Press space on a row to mark it. Nothing is removed before you review the list.",
                "Nothing marked. Press space on a row to mark it.",
            )
        };
        let text = if width_of(long) <= room { long } else { short };
        put(buf, 1, y, room, text, dim());
    } else {
        let left = format!(
            "Marked {}   {} will be freed",
            App::items_text(app.marks.len()),
            human_size(app.marked_size())
        );
        let end = put(
            buf,
            1,
            y,
            room,
            &left,
            fg(Color::Yellow).add_modifier(Modifier::BOLD),
        );
        let right = "x review & delete   u unmark all";
        let x = layout.width.saturating_sub(width_of(right) + 1);
        if x > end + 1 {
            put(buf, x, y, layout.width - x, right, plain());
        }
    }
}

fn footer(buf: &mut Buffer, app: &App, layout: Layout) {
    let dry = app.config.dry_run;
    let keys: &[(&str, &str)] = match &app.dialog {
        Some(Dialog::Confirm {
            permanent: false, ..
        }) => {
            if dry {
                &[
                    ("enter", "run dry run"),
                    ("D", "delete permanently…"),
                    ("n", "dry run off"),
                    ("esc", "cancel"),
                ]
            } else {
                &[
                    ("enter", "move to Trash"),
                    ("D", "delete permanently…"),
                    ("n", "dry run on"),
                    ("esc", "cancel"),
                ]
            }
        }
        Some(Dialog::Confirm { .. }) => &[("delete", "type to confirm"), ("esc", "cancel")],
        Some(Dialog::Removing { .. }) => &[],
        Some(Dialog::Result(_)) => &[("any key", "close")],
        None if app.help => &[("?", "close help"), ("esc", "close help"), ("q", "quit")],
        None if app.filtering => &[("enter", "keep filter"), ("esc", "clear filter")],
        None => &[
            ("↑↓/jk", "move"),
            ("←→/hl", "out/in"),
            ("1-7", "view"),
            ("space", "mark"),
            ("x", "review & delete"),
            ("/", "filter"),
            ("s", "sort"),
            ("?", "help"),
            ("q", "quit"),
        ],
    };
    let total: u16 = keys
        .iter()
        .map(|(key, what)| width_of(key) + width_of(what) + 3)
        .sum();
    let narrow = total > layout.width + 1;

    let y = layout.height - 1;
    let mut x = 1;
    for &(key, what) in keys {
        if narrow && (key == "/" || key == "s") {
            continue;
        }
        let what = if narrow && key == "x" { "review" } else { what };
        x = spans(
            buf,
            x,
            y,
            layout.width.saturating_sub(x),
            &[(key, bold()), (" ", plain()), (what, plain())],
        );
        x += if app.help || matches!(app.dialog, Some(Dialog::Confirm { .. })) {
            3
        } else {
            2
        };
        if x >= layout.width {
            break;
        }
    }
}

/// The node behind a row, if it is not a duplicate group.
pub(crate) fn key_is_node(key: Key) -> Option<crate::model::NodeId> {
    match key {
        Key::Node(id) => Some(id),
        Key::Group(_) => None,
    }
}
