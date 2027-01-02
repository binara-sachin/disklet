//! The Disks page: what fills the selected disk, and every mounted disk.

use ratatui::buffer::Buffer;

use crate::app::App;
use crate::disks::Space;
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
        let text = if app.disks_ago().is_none() {
            "Reading the disks…"
        } else {
            "No disks found."
        };
        put(buf, x, 2, inner, text, dim());
        return;
    };

    put(buf, x, 2, inner, &disk.name, bold());
    if let Some(space) = disk.space {
        right(buf, 2, &used_text(space.used, space.total), plain());
    }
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
    let note = if disk.space.is_none() {
        "This disk did not answer. Press r to ask it again.".to_string()
    } else if app.scanning() && disk.scanned {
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
    let bottom = layout.height - 4;
    // The list follows the cursor when it is longer than the window.
    let visible = usize::from(bottom - top - 2);
    let first = (app.disk_cursor + 1).saturating_sub(visible);
    let title = if app.disks.len() > visible {
        let last = app.disks.len().min(first + visible);
        format!("All disks, {} to {last} of {}", first + 1, app.disks.len())
    } else {
        "All disks".to_string()
    };
    rule(buf, layout, top, &title, plain());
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
    let shown = app.disks.iter().enumerate().skip(first).take(visible);
    for (y, (i, disk)) in (top + 2..).zip(shown) {
        let style = if i == app.disk_cursor {
            reversed()
        } else {
            plain()
        };
        let share = disk.space.map(|s| s.share());
        let size = |of: fn(Space) -> u64| disk.space.map_or("--".into(), |s| human_size(of(s)));
        let text = format!(
            "{}{}{}{}{}{}",
            pad(&truncate_middle(&disk.name, name - 2), name),
            pad(
                &truncate_middle(&disk.device, device.saturating_sub(2)),
                device
            ),
            pad_left(&size(|s| s.total), 8),
            pad_left(&size(|s| s.used), 10),
            pad_left(&size(|s| s.available), 10),
            pad_left(
                &share.map_or("--".into(), |s| format!("{:.0}%", s * 100.0)),
                7
            ),
        );
        let mut at = put(buf, x, y, inner, &text, style) + 3;
        if layout.wide {
            at = put(buf, at, y, 10, &half_bar(share.unwrap_or(0.0), 10), plain()) + 2;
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
    if let Some(ago) = app.disks_ago() {
        right(buf, bottom + 1, &format!("read {ago}"), dim());
    }
}

#[cfg(test)]
mod tests {
    use ratatui::backend::TestBackend;
    use ratatui::crossterm::event::KeyCode;
    use ratatui::style::Modifier;
    use ratatui::Terminal;

    use super::*;
    use crate::app::tests::{app, settle};
    use crate::disks::Disk;

    const GB: u64 = 1_000_000_000;

    fn disk(name: &str, used: u64, total: u64) -> Disk {
        Disk {
            name: name.into(),
            device: format!("/dev/{name}"),
            mount: format!("/mnt/{name}").into(),
            space: Some(Space {
                total,
                used,
                available: total - used,
            }),
            scanned: false,
        }
    }

    /// The disks of the approved design, and a share that does not answer.
    fn disks() -> Vec<Disk> {
        let mut main = disk("Main", 412 * GB, 494 * GB);
        main.scanned = true;
        let mut silent = disk("Silent", 0, 0);
        silent.space = None;
        vec![
            main,
            disk("Backup", 731 * GB, 1000 * GB),
            disk("Media", 3700 * GB, 4000 * GB),
            silent,
        ]
    }

    fn press(app: &mut App, code: KeyCode) {
        app.on_key(code.into());
    }

    fn buffer(app: &mut App, width: u16, height: u16) -> Buffer {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| crate::ui::draw(frame, app)).unwrap();
        terminal.backend().buffer().clone()
    }

    fn screen(app: &mut App, width: u16, height: u16) -> String {
        crate::ui::buffer_to_text(&buffer(app, width, height))
    }

    /// The Disks page of a finished scan, with made-up disks.
    fn page() -> (tempfile::TempDir, App) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("films")).unwrap();
        std::fs::write(dir.path().join("films/a"), vec![1u8; 50_000]).unwrap();
        let mut app = app(dir.path());
        settle(&mut app);
        app.disks = disks();
        press(&mut app, KeyCode::Char('d'));
        (dir, app)
    }

    /// The name on the selected row of the table.
    fn selected(app: &mut App) -> String {
        let buf = buffer(app, 80, 24);
        let row = (11..20)
            .find(|&y| buf[(2, y)].modifier.contains(Modifier::REVERSED))
            .expect("a selected row");
        (2..19).map(|x| buf[(x, row)].symbol()).collect::<String>()
    }

    #[track_caller]
    fn assert_has(text: &str, part: &str) {
        assert!(text.contains(part), "missing {part:?} in:\n{text}");
    }

    #[test]
    fn the_scanned_disk_shows_what_fills_it() {
        let (_dir, mut app) = page();
        for (width, height) in [(80, 24), (100, 30), (120, 34)] {
            let text = screen(&mut app, width, height);
            assert_has(&text, "[Disks]");
            assert_has(&text, "412 of 494 GB used");
            assert_has(&text, "▄ films");
            assert_has(&text, "▄ Outside ~");
            assert_has(&text, "░ Free");
            assert_has(&text, "Main");
            assert_has(&text, "82.0 GB");
            assert_has(&text, "83%");
            assert_has(&text, "/mnt/Media");
            assert!(!text.contains("Not scanned"), "{text}");
            // The filesystem is left out where the folders need the room.
            assert_eq!(text.contains("/dev/Main"), width == 120, "{text}");
        }
        let text = screen(&mut app, 80, 24);
        assert!(text.lines().all(|l| l.chars().count() == 80), "{text}");
    }

    #[test]
    fn arrows_choose_a_disk_and_stop_at_the_ends() {
        let (_dir, mut app) = page();
        press(&mut app, KeyCode::Up);
        assert_eq!(selected(&mut app).trim(), "Main");
        press(&mut app, KeyCode::Down);
        assert_eq!(selected(&mut app).trim(), "Backup");
        press(&mut app, KeyCode::Char('j'));
        assert_eq!(selected(&mut app).trim(), "Media");
        for _ in 0..5 {
            press(&mut app, KeyCode::Down);
        }
        assert_eq!(selected(&mut app).trim(), "Silent");
        press(&mut app, KeyCode::Char('k'));
        assert_eq!(selected(&mut app).trim(), "Media");
    }

    #[test]
    fn a_disk_that_was_not_scanned_says_how_to_scan_it() {
        let (_dir, mut app) = page();
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Down);
        for (width, height) in [(80, 24), (120, 34)] {
            let text = screen(&mut app, width, height);
            assert_has(&text, "3.7 of 4.0 TB used");
            assert_has(&text, "▄ Used");
            assert_has(
                &text,
                "Not scanned. To see what fills it, run: disklet /mnt/Media",
            );
            assert!(!text.contains("films"), "{text}");
        }
    }

    #[test]
    fn a_disk_that_does_not_answer_is_still_listed() {
        let (_dir, mut app) = page();
        for _ in 0..3 {
            press(&mut app, KeyCode::Down);
        }
        let text = screen(&mut app, 120, 34);
        assert_has(&text, "This disk did not answer. Press r to ask it again.");
        let row = text.lines().find(|l| l.contains("/mnt/Silent")).unwrap();
        assert_eq!(row.matches("--").count(), 4, "{row}");
    }

    #[test]
    fn the_folders_wait_for_the_scan() {
        let dir = tempfile::tempdir().unwrap();
        // Nothing is pumped, so the scan stays unfinished.
        let mut app = app(dir.path());
        press(&mut app, KeyCode::Char('d'));
        assert_has(&screen(&mut app, 80, 24), "Reading the disks…");
        app.disks = disks();
        let text = screen(&mut app, 80, 24);
        assert_has(&text, "The folders appear here when the scan finishes.");
        assert_has(&text, "▄ Used");
        assert_has(&text, "scanning");
        assert!(!text.contains("Outside"), "{text}");
        press(&mut app, KeyCode::Down);
        assert_has(&screen(&mut app, 80, 24), "Not scanned.");
    }

    #[test]
    fn a_long_list_follows_the_cursor() {
        let (_dir, mut app) = page();
        app.disks
            .extend((0..12).map(|i| disk(&format!("Extra{i}"), GB, 2 * GB)));
        assert_has(&screen(&mut app, 80, 24), "All disks, 1 to 8 of 16");
        for _ in 0..15 {
            press(&mut app, KeyCode::Down);
        }
        assert_has(&screen(&mut app, 80, 24), "All disks, 9 to 16 of 16");
        assert_eq!(selected(&mut app).trim(), "Extra11");
    }
}
