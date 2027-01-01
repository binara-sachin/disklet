//! The view list, the current level and the preview.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};

use crate::app::{open_hint, App, Dupes, Key, View};
use crate::classify::Category;
use crate::fmt::{
    age, bar, display_name, files_text, human_count, human_size, truncate_keep_leaf,
    truncate_keep_parent_start, truncate_middle,
};
use crate::model::{NodeId, ScanState};
use crate::safety::Refusal;
use crate::scan::EntryKind;

use super::{
    bold, dim, fg, pad, pad_left, plain, put, reversed, root_name, spans, tilde, wrap, Layout,
};

/// Name of an opened level.
pub(super) fn level_name(app: &App, key: Key) -> String {
    match key {
        Key::Node(id) => display_name(&app.tree.node(id).name),
        Key::Group(g) => app.group_name(&app.copies(g)),
    }
}

pub(super) fn draw(buf: &mut Buffer, app: &mut App, layout: Layout) {
    // Keep the cursor in view.
    let page = usize::from(layout.list.height).max(1);
    app.page = page;
    app.offset = app
        .offset
        .min(app.rows.len().saturating_sub(page))
        .min(app.cursor);
    if app.cursor >= app.offset + page {
        app.offset = app.cursor + 1 - page;
    }

    borders(buf, app, layout);
    if layout.wide {
        view_list(buf, app, layout.view);
    }
    list(buf, app, layout.list);
    preview(buf, app, layout.preview);
}

fn borders(buf: &mut Buffer, app: &App, layout: Layout) {
    let list_title = match app.stack.last() {
        // Without the breadcrumb's room, the title says where this level is.
        Some(&Key::Node(id)) if !layout.wide => truncate_keep_leaf(
            &tilde(app, &app.tree.path(id)),
            usize::from(layout.list.width.saturating_sub(4)),
        ),
        Some(&key) => level_name(app, key),
        None if app.view == View::Folders => root_name(app),
        None => app.view.title().to_string(),
    };
    let preview_title = app
        .current()
        .map_or_else(String::new, |row| match row.key.node() {
            Some(id) => display_name(&app.tree.node(id).name),
            None => row.label.clone(),
        });

    let mut boxes = vec![
        (layout.list, list_title, bold()),
        (layout.preview, preview_title, dim()),
    ];
    if layout.wide {
        boxes.insert(0, (layout.view, "View".to_string(), dim()));
    }
    let (top, bottom) = (layout.top, layout.bottom);
    let last = boxes.len() - 1;
    for (i, (rect, title, style)) in boxes.into_iter().enumerate() {
        let left = rect.x - 1;
        let right = rect.x + rect.width;
        let line = "─".repeat(usize::from(rect.width));
        put(buf, rect.x, top, rect.width, &line, plain());
        put(buf, rect.x, bottom, rect.width, &line, plain());
        if !title.is_empty() {
            let title = truncate_middle(&title, usize::from(rect.width.saturating_sub(4)));
            spans(
                buf,
                rect.x + 1,
                top,
                rect.width - 1,
                &[(" ", plain()), (&title, style), (" ", plain())],
            );
        }
        for y in top + 1..bottom {
            put(buf, left, y, 1, "│", plain());
            put(buf, right, y, 1, "│", plain());
        }
        put(buf, left, top, 1, if i == 0 { "┌" } else { "┬" }, plain());
        put(
            buf,
            left,
            bottom,
            1,
            if i == 0 { "└" } else { "┴" },
            plain(),
        );
        if i == last {
            put(buf, right, top, 1, "┐", plain());
            put(buf, right, bottom, 1, "┘", plain());
        }
    }
}

/// The size column of a view, including the growing cell.
pub(super) fn view_size(app: &App, view: View) -> String {
    let sized = |bytes: u64, growing: bool| {
        let plus = if growing { "+" } else { " " };
        format!("{}{plus}", pad_left(&human_size(bytes), 8))
    };
    let missing = |text: &str| format!("{} ", pad_left(text, 8));
    match view {
        View::Folders => sized(app.tree.node(app.tree.root()).size, app.scanning()),
        View::Duplicates => match app.duplicate_total() {
            Some(bytes) => sized(bytes, false),
            None if !app.scanning() && matches!(app.dupes, Dupes::NotStarted) => missing("press 6"),
            None => missing("--"),
        },
        View::Marked if app.marks.is_empty() => missing("none"),
        View::Marked => sized(app.marked_size(), false),
        _ => {
            let category = view.category().expect("category view");
            sized(
                app.tree.category_total(category),
                app.tree.category_growing(category),
            )
        }
    }
}

fn view_list(buf: &mut Buffer, app: &App, rect: Rect) {
    let put_line = |buf: &mut Buffer, row: u16, text: &str, style: Style| {
        if row < rect.height {
            put(buf, rect.x, rect.y + row, rect.width, text, style);
        }
    };
    let rows = [0, 3, 4, 5, 6, 7, 10];
    for (i, (view, row)) in View::ALL.into_iter().zip(rows).enumerate() {
        let mut name = view.title().to_string();
        if view == View::Marked && !app.marks.is_empty() {
            name = format!("{name}  {}", app.marks.len());
        }
        let active = view == app.view;
        let mut number = if active { reversed() } else { plain() };
        let mut label = if active { bold() } else { plain() };
        if view == View::Marked && !app.marks.is_empty() {
            number = number.fg(Color::Yellow);
            label = fg(Color::Yellow).add_modifier(Modifier::BOLD);
        }
        spans(
            buf,
            rect.x,
            rect.y + row,
            rect.width,
            &[
                (&(i + 1).to_string(), number),
                (" ", plain()),
                (&pad(&name, 15), label),
                (&view_size(app, view), label),
            ],
        );
    }
    put_line(buf, 2, "  Reclaimable", dim());
    put_line(buf, 9, "  To review", dim());

    if app.scanning() {
        put_line(buf, 14, "+ still growing", dim());
        put_line(buf, 15, "-- waits for the scan", dim());
    } else if let Some((total, available)) = app.disk.filter(|&(total, _)| total > 0) {
        let used = total.saturating_sub(available);
        let cells = usize::from(rect.width.saturating_sub(3));
        let filled = ((used as f64 / total as f64) * cells as f64).round() as usize;
        let filled = filled.min(cells);
        let gauge = format!("  {}{}", "█".repeat(filled), "░".repeat(cells - filled));

        let total_text = human_size(total);
        let mut used_text = human_size(used);
        if let (Some((number, unit)), Some((_, total_unit))) =
            (used_text.split_once(' '), total_text.split_once(' '))
        {
            if unit == total_unit {
                used_text = number.to_string();
            }
        }
        put_line(buf, 13, "  Disk", dim());
        put_line(buf, 14, &gauge, plain());
        put_line(
            buf,
            15,
            &format!("  {used_text} of {total_text} used"),
            plain(),
        );
        put_line(
            buf,
            16,
            &format!("  {} free", human_size(available)),
            plain(),
        );
    }
}

/// How a node is marked or protected.
#[derive(Clone, Copy, PartialEq)]
enum Mark {
    None,
    Own,
    Inherited,
    Protected,
}

fn mark_of(app: &App, id: NodeId) -> Mark {
    if app.marks.contains(&id) {
        Mark::Own
    } else if app.marked_ancestor(id).is_some() {
        Mark::Inherited
    } else if app.refusal(id).is_some() || app.tree.has_unknown(id) {
        Mark::Protected
    } else {
        Mark::None
    }
}

impl Mark {
    fn marker(self) -> &'static str {
        match self {
            Mark::None => "[ ]",
            Mark::Own | Mark::Inherited => "[x]",
            Mark::Protected => " - ",
        }
    }

    /// Style of the marker, and of the rest of the row.
    fn styles(self) -> (Style, Style) {
        match self {
            Mark::None => (plain(), plain()),
            Mark::Own => (fg(Color::Yellow).add_modifier(Modifier::BOLD), bold()),
            Mark::Inherited => (fg(Color::Yellow), plain()),
            Mark::Protected => (dim(), dim()),
        }
    }
}

/// A node's size column and growing cell.
fn size_cells(app: &App, id: NodeId, size: u64) -> (String, &'static str) {
    match app.tree.node(id).state {
        ScanState::Queued => (pad_left("queued", 8), " "),
        ScanState::Scanning => (pad_left(&human_size(size), 8), "+"),
        ScanState::Done => (pad_left(&human_size(size), 8), " "),
    }
}

fn is_dir(app: &App, id: NodeId) -> bool {
    app.tree.node(id).kind == EntryKind::Dir
}

/// `labels` cut to `width`. The copies of a duplicate keep the start of their
/// folder; other rows do so only where two would otherwise look the same.
fn cut_labels(labels: &[&str], width: usize, copies: bool) -> Vec<String> {
    if copies {
        return labels
            .iter()
            .map(|label| truncate_keep_parent_start(label, width))
            .collect();
    }
    let cut: Vec<String> = labels
        .iter()
        .map(|label| truncate_keep_leaf(label, width))
        .collect();
    labels
        .iter()
        .zip(&cut)
        .map(|(label, short)| {
            if cut.iter().filter(|&other| other == short).count() > 1 {
                truncate_keep_parent_start(label, width)
            } else {
                short.clone()
            }
        })
        .collect()
}

/// The visible rows' labels, cut to `width`.
fn row_labels(app: &App, width: usize) -> Vec<String> {
    let labels: Vec<&str> = app
        .rows
        .iter()
        .skip(app.offset)
        .take(app.page)
        .map(|r| r.label.as_str())
        .collect();
    let copies = matches!(app.stack.last(), Some(Key::Group(_)));
    cut_labels(&labels, width, copies)
}

fn list(buf: &mut Buffer, app: &App, rect: Rect) {
    let name_width = usize::from(rect.width.saturating_sub(17));
    let largest = app.rows.iter().map(|r| r.size).max().unwrap_or(0);
    let visible = app.rows.iter().enumerate().skip(app.offset).take(app.page);
    let labels = row_labels(app, name_width);
    for (line, ((index, row), label)) in visible.zip(labels).enumerate() {
        let y = rect.y + line as u16;
        let (mark, size, growing, openable) = match row.key {
            Key::Node(id) => {
                let (size, growing) = size_cells(app, id, row.size);
                (mark_of(app, id), size, growing, is_dir(app, id))
            }
            Key::Group(g) => {
                let marked = app.copies(g).iter().any(|&id| app.is_marked(id));
                let mark = if marked { Mark::Inherited } else { Mark::None };
                (mark, pad_left(&human_size(row.size), 8), " ", true)
            }
        };
        // A group cannot be marked itself, so it has a box only once a copy is.
        let marker = match (row.key, mark) {
            (Key::Group(_), Mark::None) => "   ",
            _ => mark.marker(),
        };
        let (mut marker_style, mut name_style) = mark.styles();
        let mut size_style = if mark == Mark::Protected {
            dim()
        } else {
            plain()
        };
        let bar_style = match mark {
            Mark::Own => fg(Color::Yellow).add_modifier(Modifier::BOLD),
            Mark::Protected => dim(),
            Mark::None | Mark::Inherited => plain(),
        };
        if index == app.cursor {
            marker_style = marker_style.add_modifier(Modifier::REVERSED);
            name_style = reversed();
            size_style = reversed();
        }
        let fraction = if largest == 0 {
            0.0
        } else {
            row.size as f64 / largest as f64
        };
        let name = pad(&label, name_width);
        spans(
            buf,
            rect.x,
            y,
            rect.width,
            &[
                (marker, marker_style),
                (" ", name_style),
                (&name, name_style),
                (&size, size_style),
                (growing, size_style),
                (&bar(fraction, 3), bar_style),
                (if openable { "▸" } else { " " }, fg(Color::Cyan)),
            ],
        );
    }

    let below = app.rows.len().saturating_sub(app.offset);
    let message = if app.view == View::Duplicates && app.stack.is_empty() {
        match &app.dupes {
            _ if app.scanning() => {
                Some("Duplicates are checked after the scan finishes.".to_string())
            }
            Dupes::Running { hashed, total, .. } => Some(format!(
                "Comparing files…  {} of {}",
                human_size(*hashed),
                human_size(*total)
            )),
            Dupes::Done(_) if app.rows.is_empty() && app.filter.is_empty() => {
                Some("No duplicate files found.".to_string())
            }
            _ => None,
        }
    } else if app.rows.is_empty() {
        let text = if !app.filter.is_empty() {
            "No names match the filter."
        } else if app.scanning() {
            "Reading…"
        } else if app.view == View::Marked {
            "Nothing marked."
        } else {
            "Nothing here."
        };
        Some(text.to_string())
    } else {
        None
    };
    if let Some(message) = message {
        let width = usize::from(rect.width.saturating_sub(2));
        for (i, line) in wrap(&message, width).iter().enumerate() {
            put(
                buf,
                rect.x + 1,
                rect.y + i as u16,
                rect.width - 1,
                line,
                dim(),
            );
        }
    }

    if app.view == View::Marked && app.stack.is_empty() && !app.rows.is_empty() {
        let hints = [
            "space unmarks a row",
            "u unmarks everything",
            "x opens the review",
        ];
        let start = below as u16 + 1;
        if usize::from(start) + hints.len() <= usize::from(rect.height) {
            for (i, hint) in hints.iter().enumerate() {
                let y = rect.y + start + i as u16;
                put(buf, rect.x + 4, y, rect.width - 4, hint, dim());
            }
        }
    }
}

/// What kind of thing a node is, and how to get it back.
fn kind_lines(app: &App, id: NodeId) -> Vec<String> {
    let node = app.tree.node(id);
    let mut lines = Vec::new();
    if let Some(tag) = node.tag {
        match tag.category {
            Category::BuildArtifacts => lines.push(format!("Build artifact ({})", tag.tool)),
            _ => lines.push("Cache".to_string()),
        }
        if let Some(hint) = tag.hint {
            lines.push(format!("Rebuild with: {hint}"));
        }
        return lines;
    }
    if node.kind == EntryKind::Symlink {
        lines.push("Symbolic link; target is kept".to_string());
    }
    let listed = |category| app.tree.items(category).contains(&id);
    if node.kind == EntryKind::File && listed(Category::LargeFiles) {
        lines.push("Large file".to_string());
    }
    if listed(Category::OldDownloads) {
        lines.push("Old download".to_string());
    }
    lines
}

/// Why a protected node cannot be marked.
fn protection_lines(app: &App, id: NodeId, width: usize) -> Vec<String> {
    let Some(refusal) = app.refusal(id) else {
        return Vec::new();
    };
    let reason = match &refusal {
        Refusal::Protected(reason) => (*reason).to_string(),
        other => other.to_string(),
    };
    wrap(
        &format!("Protected: {reason}.{}", open_hint(&refusal)),
        width,
    )
}

/// The facts about a node shown under the preview.
fn details(app: &App, id: NodeId, width: usize) -> Vec<String> {
    let node = app.tree.node(id);
    let path = truncate_middle(&tilde(app, &app.tree.path(id)), width);
    let ago = match age(app.config.classify.now, app.last_used(id)).as_str() {
        "--" => None,
        "today" => Some("last used today".to_string()),
        text => Some(format!("last used {text} ago")),
    };
    let mut lines = vec![path];
    if node.kind == EntryKind::Dir {
        let mut line = files_text(node.files);
        if let Some(ago) = ago {
            line = format!("{line}  {ago}");
        }
        lines.push(line);
        if node.skipped {
            lines.push("Other filesystem; not scanned".to_string());
        } else if node.error {
            lines.push("Unreadable; contents unknown".to_string());
        }
        lines.extend(protection_lines(app, id, width));
        lines.extend(kind_lines(app, id));
    } else {
        lines.push(format!("{}  {}", human_size(node.size), files_text(1)));
        lines.extend(protection_lines(app, id, width));
        let kind = kind_lines(app, id);
        if !kind.is_empty() {
            lines.push(String::new());
            lines.extend(kind);
        }
        lines.extend(ago);
    }
    lines
}

fn preview(buf: &mut Buffer, app: &App, rect: Rect) {
    let Some(row) = app.current() else { return };
    let text_width = usize::from(rect.width.saturating_sub(2));
    let text = |buf: &mut Buffer, line: u16, content: &str, style: Style| {
        if line < rect.height {
            put(
                buf,
                rect.x + 1,
                rect.y + line,
                rect.width - 1,
                content,
                style,
            );
        }
    };

    let (mut children, detail) = match row.key {
        Key::Node(id) if is_dir(app, id) => (
            app.tree.node(id).children.clone(),
            details(app, id, text_width),
        ),
        Key::Node(id) => {
            for (i, line) in details(app, id, text_width).iter().enumerate() {
                text(buf, i as u16, line, plain());
            }
            (Vec::new(), Vec::new())
        }
        Key::Group(g) => {
            let copies = app.copies(g);
            let each = copies.first().map_or(0, |&id| app.tree.node(id).size);
            let detail = vec![
                format!("{} copies, {} each", copies.len(), human_size(each)),
                "Open the group to choose.".to_string(),
            ];
            (copies, detail)
        }
    };

    // Rule, detail lines, then a blank line.
    let reserved = if detail.is_empty() {
        0
    } else {
        detail.len() as u16 + 2
    };
    let space = usize::from(rect.height.saturating_sub(reserved));

    children.sort_by(|&a, &b| {
        let (a, b) = (app.tree.node(a), app.tree.node(b));
        b.size.cmp(&a.size).then_with(|| a.name.cmp(&b.name))
    });
    let shown = if children.len() > space {
        space.saturating_sub(1)
    } else {
        children.len()
    };
    let name_width = usize::from(rect.width.saturating_sub(15));
    let copy_labels = match row.key {
        Key::Group(g) => app.copy_labels(g),
        Key::Node(_) => Vec::new(),
    };
    let labels: Vec<String> = children
        .iter()
        .take(shown)
        .map(|&id| {
            copy_labels
                .iter()
                .find(|(copy, _)| *copy == id)
                .map_or_else(
                    || display_name(&app.tree.node(id).name),
                    |(_, label)| label.clone(),
                )
        })
        .collect();
    let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
    let labels = cut_labels(&labels, name_width, matches!(row.key, Key::Group(_)));
    for (line, (&id, label)) in children.iter().zip(&labels).enumerate() {
        let mark = mark_of(app, id);
        let (marker_style, style) = mark.styles();
        let node = app.tree.node(id);
        let (size, growing) = size_cells(app, id, node.size);
        let arrow = if node.kind == EntryKind::Dir {
            "▸"
        } else {
            " "
        };
        spans(
            buf,
            rect.x,
            rect.y + line as u16,
            rect.width,
            &[
                (" ", plain()),
                (mark.marker(), marker_style),
                (" ", style),
                (&pad(label, name_width), style),
                (&size, style),
                (growing, style),
                (arrow, fg(Color::Cyan)),
            ],
        );
    }
    if shown < children.len() && space > 0 {
        let rest = children[shown..]
            .iter()
            .map(|&id| app.tree.node(id).size)
            .fold(0u64, |a, b| a.saturating_add(b));
        let more = format!("{} more", human_count((children.len() - shown) as u64));
        let line = format!(
            "     {}{}",
            pad(&more, name_width),
            pad_left(&human_size(rest), 8)
        );
        put(buf, rect.x, rect.y + shown as u16, rect.width, &line, dim());
    }

    if !detail.is_empty() {
        let first = rect.height.saturating_sub(detail.len() as u16 + 2);
        text(buf, first, &"─".repeat(text_width), plain());
        for (i, line) in detail.iter().enumerate() {
            let line = truncate_middle(line, text_width);
            text(buf, first + 1 + i as u16, &line, plain());
        }
    }
}
