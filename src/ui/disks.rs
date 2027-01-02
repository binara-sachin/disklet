//! The Disks page: what fills the selected disk, and every mounted disk.

use ratatui::buffer::Buffer;

use crate::app::App;
use crate::fmt::{display_path, half_bar, human_size, truncate_middle};

use super::columns::used_text;
use super::{
    bold, dim, legend, pad, pad_left, plain, put, reversed, rule, usage_bar, width_of, Layout,
};

pub(super) fn draw(buf: &mut Buffer, app: &App, layout: Layout) {
    let (x, inner) = (2, layout.width - 4);
    let right = |buf: &mut Buffer, y, text: &str, style| {
        put(
            buf,
            layout.width - 2 - width_of(text),
            y,
            width_of(text),
            text,
            style,
        );
    };
    let Some(disk) = app.disks.get(app.disk_cursor) else {
        put(buf, x, 2, inner, "No disks found.", dim());
        return;
    };

    put(buf, x, 2, inner, &disk.name, bold());
    right(buf, 2, &used_text(disk.used(), disk.total), plain());
    let segments = app.segments(disk);
    for y in [4, 5] {
        usage_bar(buf, x, y, inner, &segments);
    }
    // The legend, in as many equal columns as fit.
    let columns = if layout.wide { 4 } else { 3 };
    let width = inner / columns;
    for (i, segment) in segments.iter().enumerate() {
        let i = i as u16;
        legend(
            buf,
            x + i % columns * width,
            7 + i / columns,
            width - 3,
            segment,
        );
    }
    let note = if app.scanning() && disk.scanned {
        "The folders appear here when the scan finishes.".to_string()
    } else if disk.scanned {
        String::new()
    } else {
        format!(
            "Not scanned. To see what fills it, run: disklet {}",
            display_path(&disk.mount)
        )
    };
    put(buf, x, 9, inner, &note, dim());

    let top = if layout.wide { 11 } else { 10 };
    rule(buf, layout, top, "All disks", plain());
    // The filesystem goes first when the mount points need the room.
    let full = layout.width >= 108;
    let name = 17;
    let device = if full { 16 } else { 0 };
    let head = format!(
        "{}{}{}{}{}{}   {}",
        pad("Disk", name),
        pad(if full { "Filesystem" } else { "" }, device),
        pad_left("Size", 8),
        pad_left("Used", 10),
        pad_left("Free", 10),
        pad_left("Use%", 7),
        if layout.wide {
            "            Mounted on"
        } else {
            "Mounted on"
        },
    );
    put(buf, x, top + 1, inner, &head, dim());
    let bottom = layout.height - 4;
    for (i, disk) in app.disks.iter().enumerate() {
        let y = top + 2 + i as u16;
        if y >= bottom {
            break;
        }
        let style = if i == app.disk_cursor {
            reversed()
        } else {
            plain()
        };
        let share = disk.used() as f64 / disk.total.max(1) as f64;
        let text = format!(
            "{}{}{}{}{}{}",
            pad(&truncate_middle(&disk.name, name - 2), name),
            pad(
                &truncate_middle(&disk.device, device.saturating_sub(2)),
                device
            ),
            pad_left(&human_size(disk.total), 8),
            pad_left(&human_size(disk.used()), 10),
            pad_left(&human_size(disk.available), 10),
            pad_left(&format!("{:.0}%", share * 100.0), 7),
        );
        let mut at = put(buf, x, y, inner, &text, style) + 3;
        if layout.wide {
            at = put(buf, at, y, 10, &half_bar(share, 10), plain()) + 2;
        }
        let room = (layout.width - 2).saturating_sub(at);
        put(
            buf,
            at,
            y,
            room,
            &truncate_middle(&display_path(&disk.mount), room.into()),
            plain(),
        );
    }
    rule(buf, layout, bottom, "", plain());
    let note = "System volumes sharing a disk's space are left out.";
    put(buf, x, bottom + 1, inner, note, dim());
    right(buf, bottom + 1, &format!("read {}", app.disks_ago()), dim());
}
