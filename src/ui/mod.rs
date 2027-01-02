//! Renders the app: header, columns, status line, footer and dialogs.

mod columns;
mod dialog;
mod disks;

use std::path::Path;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::Frame;
use unicode_width::UnicodeWidthStr;

use crate::app::{App, Dialog, Fill, Page, Review, Segment, View};
use crate::fmt::{display_path, human_count, human_rate, human_size, items_text, truncate_middle};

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
    out.extend(std::iter::repeat_n(' ', width.saturating_sub(text.width())));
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
    match &app.config.home {
        Some(home) => match path.strip_prefix(home) {
            Ok(rest) if rest.as_os_str().is_empty() => "~".to_string(),
            Ok(rest) => format!("~{}{}", std::path::MAIN_SEPARATOR, display_path(rest)),
            Err(_) => display_path(path),
        },
        None => display_path(path),
    }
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
        // Below the columns: status, footer and the window's border.
        let bottom = height - 4;
        let body = bottom - top - 1;
        let rect = |x, width| Rect::new(x, top + 1, width, body);
        let (view, list, preview) = if wide {
            let list = 36 + (width - 100) / 2;
            (
                rect(1, 27),
                rect(29, list),
                rect(30 + list, width - 31 - list),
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

/// A side of the window: nine tenths of the terminal, but not below `comfortable`
/// while the terminal has that much.
fn window_side(total: u16, comfortable: u16) -> u16 {
    let side = (total - total / 10).max(comfortable.min(total));
    // Equal margins on both sides.
    side + (total - side) % 2
}

/// Draws one frame: a bordered window in the middle of the terminal.
pub fn draw(frame: &mut Frame, app: &mut App) {
    let area = frame.area();
    let buf = frame.buffer_mut();
    app.too_small = area.width < MIN_WIDTH || area.height < MIN_HEIGHT;
    if app.too_small {
        let width = usize::from(area.width);
        // The sizes are kept whole: only the words before them wrap.
        let needs = "Disklet needs at least";
        let least = format!("{MIN_WIDTH} × {MIN_HEIGHT}");
        let mut lines = wrap(&format!("{needs} {least}"), width);
        if lines.len() > 1 {
            lines = wrap(needs, width);
            lines.push(least);
        }
        lines.push(format!("(now {} × {})", area.width, area.height));
        lines.extend(wrap("Enlarge the window, or press q to quit.", width));
        let top = area.height.saturating_sub(lines.len() as u16) / 2;
        for (y, line) in (top..).zip(&lines) {
            let x = area.width.saturating_sub(width_of(line)) / 2;
            put(buf, x, y, area.width, line, plain());
        }
        return;
    }
    let (width, height) = (window_side(area.width, 100), window_side(area.height, 30));
    let mut window = Buffer::empty(Rect::new(0, 0, width, height));
    draw_window(&mut window, app, Layout::new(width, height));
    let (left, top) = ((area.width - width) / 2, (area.height - height) / 2);
    for y in 0..height {
        for x in 0..width {
            buf[(left + x, top + y)] = window[(x, y)].clone();
        }
    }
}

fn draw_window(buf: &mut Buffer, app: &mut App, layout: Layout) {
    let (width, height) = (layout.width, layout.height);
    window_border(buf, layout);
    title(buf, app, layout);
    if app.screen == Page::Disks {
        disks::draw(buf, app, layout);
    } else {
        if layout.wide {
            breadcrumb(buf, app, layout);
        } else {
            switcher(buf, app, layout);
        }
        columns::draw(buf, app, layout);
        status(buf, app, layout);
    }

    if app.dialog.is_some() || app.help {
        for y in 1..height - 2 {
            for x in 1..width - 1 {
                buf[(x, y)].modifier.insert(Modifier::DIM);
            }
        }
    }
    footer(buf, app, layout);
    let mut max_scroll = 0;
    match &app.dialog {
        Some(Dialog::Confirm(review)) => max_scroll = dialog::confirm(buf, app, layout, review),
        Some(Dialog::Removing { state, .. }) => dialog::removing(buf, app, layout, state),
        Some(Dialog::Result(report)) => dialog::result(buf, app, layout, report),
        None if app.help => dialog::help(buf, layout),
        None => {}
    }
    if let Some(Dialog::Confirm(review)) = &mut app.dialog {
        review.max_scroll = max_scroll;
        review.scroll = review.scroll.min(max_scroll);
    }
}

/// The heavy border that sets the window apart from the terminal.
fn window_border(buf: &mut Buffer, layout: Layout) {
    let (right, bottom) = (layout.width - 1, layout.height - 1);
    let line = "━".repeat(usize::from(layout.width - 2));
    for (y, ends) in [(0, ["┏", "┓"]), (bottom, ["┗", "┛"])] {
        put(buf, 1, y, layout.width - 2, &line, plain());
        put(buf, 0, y, 1, ends[0], plain());
        put(buf, right, y, 1, ends[1], plain());
    }
    for y in 1..bottom {
        put(buf, 0, y, 1, "┃", plain());
        put(buf, right, y, 1, "┃", plain());
    }
}

/// A rule across the window with a title, joined to its border.
pub(crate) fn rule(buf: &mut Buffer, layout: Layout, y: u16, title: &str, style: Style) {
    let line = "─".repeat(usize::from(layout.width - 2));
    put(buf, 0, y, 1, "┠", plain());
    put(buf, 1, y, layout.width - 2, &line, plain());
    put(buf, layout.width - 1, y, 1, "┨", plain());
    if !title.is_empty() {
        put(buf, 2, y, layout.width - 4, &format!(" {title} "), style);
    }
}

/// Style and glyph of a part of the usage bar.
fn part_look(part: Fill) -> (&'static str, Style) {
    const FOLDERS: [Color; 4] = [Color::Blue, Color::Magenta, Color::Cyan, Color::Green];
    match part {
        Fill::Folder(rank) => ("█", fg(FOLDERS[rank % FOLDERS.len()])),
        Fill::Other | Fill::Used => ("█", plain()),
        Fill::Outside => ("█", dim()),
        Fill::Free => ("░", plain()),
    }
}

/// A disk's usage bar. Each used part ends in a thin gap, so that the parts can be
/// told apart without colour.
pub(crate) fn usage_bar(buf: &mut Buffer, x: u16, y: u16, cells: u16, segments: &[Segment]) {
    let total: u128 = segments.iter().map(|s| u128::from(s.size)).sum();
    let (mut at, mut sum) = (0u16, 0u128);
    for segment in segments {
        sum += u128::from(segment.size);
        let end = ((sum * u128::from(cells) + total / 2) / total.max(1)) as u16;
        let (glyph, style) = part_look(segment.part);
        for cell in at..end {
            let last = cell + 1 == end && segment.part != Fill::Free;
            put(buf, x + cell, y, 1, if last { "▉" } else { glyph }, style);
        }
        at = end;
    }
}

/// `▄ Developer     152 GB`, `width` columns wide.
pub(crate) fn legend(buf: &mut Buffer, x: u16, y: u16, width: u16, segment: &Segment) {
    let (glyph, style) = part_look(segment.part);
    // Half a row high, so that swatches below each other stay apart.
    let glyph = if glyph == "█" { "▄" } else { glyph };
    let room = usize::from(width.saturating_sub(11));
    let label = pad(&truncate_middle(&segment.label, room), room);
    let size = pad_left(&human_size(segment.size), 8);
    let pieces = [
        (glyph, style),
        (" ", plain()),
        (&label, plain()),
        (&size, plain()),
    ];
    spans(buf, x, y, width, &pieces);
}

/// `~` for the home folder, else the root path.
pub(crate) fn root_name(app: &App) -> String {
    tilde(app, app.tree.root_path())
}

/// The window's title: the pages on the left, the scan on the right.
fn title(buf: &mut Buffer, app: &App, layout: Layout) {
    let page = |page, name: &str| {
        if app.screen == page {
            (format!("[{name}]"), bold())
        } else {
            (format!(" {name} "), plain())
        }
    };
    let (clean, clean_style) = page(Page::CleanUp, "Clean up");
    let (disks, disks_style) = page(Page::Disks, "Disks");
    let left = [
        (" disklet ", bold()),
        ("━ ", plain()),
        (&*clean, clean_style),
        (" ", plain()),
        (&*disks, disks_style),
        (" ", plain()),
    ];
    let end = spans(buf, 2, 0, layout.width - 4, &left);

    let root = app.tree.node(app.tree.root());
    let elapsed = app.elapsed().as_secs_f64();
    let files = format!("{} files  ", human_count(root.files));
    let size = human_size(root.size);
    let tail = if app.rescanning() {
        "rescanning…".to_string()
    } else if app.scanning() {
        let rate = human_rate(root.files as f64 / elapsed.max(0.001));
        format!("scanning  {rate} files/s  {elapsed:.1}s")
    } else {
        format!("scanned {}", app.scanned_ago().unwrap_or_default())
    };
    let badge_width = if app.config.dry_run { 11 } else { 0 };
    let room = (layout.width - 2).saturating_sub(end + 2 + badge_width);
    let name = truncate_middle(&root_name(app), 24);
    let right = [
        format!(" {name}  {files}{size}  {tail} "),
        format!(" {files}{size}  {tail} "),
        format!(" {size}  {tail} "),
        format!(" {tail} "),
    ]
    .into_iter()
    .find(|text| width_of(text) <= room);
    if let Some(text) = right {
        let x = layout.width - 2 - badge_width - width_of(&text);
        put(buf, x, 0, width_of(&text), &text, plain());
    }
    if app.config.dry_run {
        put(buf, layout.width - 11, 0, 9, " DRY RUN ", badge());
    }
}

fn breadcrumb(buf: &mut Buffer, app: &App, layout: Layout) {
    let width = layout.width - 2;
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
            items_text(app.rows.len()),
            app.sort.label()
        ),
    };
    let right_x = width.saturating_sub(width_of(&right));
    let room = usize::from(right_x.saturating_sub(4));
    put(
        buf,
        2,
        1,
        width - 2,
        &truncate_middle(&crumbs, room),
        plain(),
    );
    put(buf, right_x, 1, width - right_x, &right, dim());
}

/// The one-line view list of the narrow layout.
fn switcher(buf: &mut Buffer, app: &App, layout: Layout) {
    let mut x = 2;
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
            x = put(
                buf,
                x,
                1,
                layout.width - 2 - x,
                &format!("[{name}]"),
                bold(),
            );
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
            x = put(
                buf,
                x,
                1,
                (layout.width - 2).saturating_sub(x),
                &name,
                style,
            );
        }
        x += 2;
        if x >= layout.width - 2 {
            break;
        }
    }
}

fn status(buf: &mut Buffer, app: &App, layout: Layout) {
    let y = layout.bottom + 1;
    let room = layout.width - 4;
    let warning = fg(Color::Yellow).add_modifier(Modifier::BOLD);

    if app.filtering && app.message.is_none() {
        let text = format!("filter: {}_", app.filter);
        put(buf, 2, y, room, &text, plain());
        return;
    }
    // A kept filter follows whatever else the line says.
    let suffix = if app.filter.is_empty() || app.filtering {
        String::new()
    } else {
        format!("   filter: {} (esc clears)", app.filter)
    };
    let suffix = truncate_middle(&suffix, usize::from(room));
    let left_room = room.saturating_sub(width_of(&suffix));

    let mut marked = false;
    let (text, style) = if let Some(message) = &app.message {
        (message.clone(), bold())
    } else if let Some(name) = app.fully_marked_group() {
        let text = format!("All copies of {name} are marked; none will be kept.");
        (text, warning)
    } else if app.marks.is_empty() {
        let (long, short) = if app.view == View::Duplicates && app.stack.is_empty() {
            let text = "Open a group and choose which copies to remove";
            (text, text)
        } else if app.scanning() {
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
        let text = if width_of(long) <= left_room {
            long
        } else {
            short
        };
        (text.to_string(), dim())
    } else {
        marked = true;
        let will = if app.config.dry_run { "would" } else { "will" };
        let text = format!(
            "Marked {}   {} {will} be freed",
            items_text(app.marks.len()),
            human_size(app.marked_size())
        );
        (text, warning)
    };
    let text = truncate_middle(&text, usize::from(left_room));
    let end = put(buf, 2, y, left_room, &text, style);
    let end = put(
        buf,
        end,
        y,
        (room + 2).saturating_sub(end),
        &suffix,
        plain(),
    );
    if marked {
        let right = "x review & delete   u unmark all";
        let x = layout.width.saturating_sub(width_of(right) + 2);
        if x > end + 1 {
            put(buf, x, y, layout.width - 2 - x, right, plain());
        }
    }
}

fn footer(buf: &mut Buffer, app: &App, layout: Layout) {
    let dry = app.config.dry_run;
    let keys: &[(&str, &str)] = match &app.dialog {
        Some(Dialog::Confirm(Review {
            permanent: false, ..
        })) => {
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
        Some(Dialog::Confirm(_)) => &[("type delete", "to confirm"), ("esc", "cancel")],
        Some(Dialog::Removing { .. }) => &[],
        Some(Dialog::Result(_)) => &[("any key", "close")],
        None if app.help => &[("?", "close help"), ("esc", "close help"), ("q", "quit")],
        None if app.filtering => &[("enter", "keep filter"), ("esc", "clear filter")],
        None if app.screen == Page::Disks => &[
            ("↑↓", "move"),
            ("r", "read again"),
            ("d", "back to clean up"),
            ("?", "help"),
            ("q", "quit"),
        ],
        None => &[
            ("↑↓", "move"),
            ("←→", "out/in"),
            ("1-7", "view"),
            ("space", "mark"),
            ("x", "review"),
            ("/", "filter"),
            ("s", "sort"),
            ("r", "rescan"),
            ("d", "disks"),
            ("?", "help"),
            ("q", "quit"),
        ],
    };
    let gap = if app.help || matches!(app.dialog, Some(Dialog::Confirm(_))) {
        3
    } else {
        2
    };
    let room = layout.width - 4;
    let length = |keys: &[(&str, &str)]| {
        let text: u16 = keys
            .iter()
            .map(|(k, w)| width_of(k) + width_of(w) + 1)
            .sum();
        text + gap * (keys.len() as u16).saturating_sub(1)
    };
    // What the screen or the help also shows goes first when the line is too long.
    let mut keys = keys.to_vec();
    for spare in ["1-7", "s", "/"] {
        if length(&keys) > room {
            keys.retain(|&(key, _)| key != spare);
        }
    }

    let y = layout.height - 2;
    let mut x = 2;
    for (key, what) in keys {
        let left = (layout.width - 2).saturating_sub(x);
        let pieces = [(key, bold()), (" ", plain()), (what, plain())];
        x = spans(buf, x, y, left, &pieces) + gap;
    }
}
