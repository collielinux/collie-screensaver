//! Prints the animation for another program to draw, without a display.
//!
//! The lock screen needs this: a compositor shows nothing over a locked session
//! but the locker's own surfaces, so the locker has to draw the screensaver.
//!
//! Each line is one changed row, `row<TAB>column<TAB>markup`: the row's text from
//! its first to its last visible cell, as the `<font color>` subset of HTML that
//! Qt's styled text reads. Only foreground colors are carried.

use std::{
    fmt::Write as _,
    io::{ErrorKind, Write},
    thread,
    time::{Duration, Instant},
};

use anyhow::Result;

use crate::{
    engine::{Animation, FRAME_RATE},
    options::Options,
    vt::Cell,
};

/// Frames written a second; ttfx still steps at its own rate in between.
const STREAM_RATE: u32 = 30;

pub fn run(input: String, options: Options, out: &mut impl Write) -> Result<()> {
    let cols = if options.cols > 0 { options.cols } else { 80 };
    let rows = if options.rows > 0 { options.rows } else { 24 };
    let mut animation = Animation::new(input, options, cols, rows)?;
    let mut shown = vec![Cell::default(); animation.cells().len()];
    let mut due = Instant::now();
    loop {
        for _ in 0..FRAME_RATE / STREAM_RATE {
            animation.advance_deferred()?;
        }
        animation.rasterize_pending()?;
        let lines = changed_rows(animation.cells(), &mut shown, cols as usize);
        if let Err(error) = out.write_all(lines.as_bytes()).and_then(|()| out.flush()) {
            // The reader has gone, which is how this ends.
            if error.kind() == ErrorKind::BrokenPipe {
                return Ok(());
            }
            return Err(error.into());
        }
        // Behind schedule, carry on from now rather than rush to catch up.
        due = (due + Duration::from_secs(1) / STREAM_RATE).max(Instant::now());
        thread::sleep(due.saturating_duration_since(Instant::now()));
    }
}

fn changed_rows(cells: &[Cell], shown: &mut [Cell], cols: usize) -> String {
    let mut lines = String::new();
    for (row, (now, before)) in cells.chunks(cols).zip(shown.chunks_mut(cols)).enumerate() {
        if now == before {
            continue;
        }
        before.copy_from_slice(now);
        let visible = |cell: &Cell| cell.ch != ' ' && !cell.ch.is_control();
        let first = now.iter().position(visible).unwrap_or(0);
        let end = now.iter().rposition(visible).map_or(first, |last| last + 1);
        let _ = write!(lines, "{row}\t{first}\t");
        let mut color = None;
        for cell in &now[first..end] {
            if visible(cell) && color != Some(cell.fg) {
                if color.is_some() {
                    lines.push_str("</font>");
                }
                let [r, g, b] = cell.fg;
                let _ = write!(lines, "<font color=\"#{r:02x}{g:02x}{b:02x}\">");
                color = Some(cell.fg);
            }
            match cell.ch {
                '<' => lines.push_str("&lt;"),
                '>' => lines.push_str("&gt;"),
                '&' => lines.push_str("&amp;"),
                ch if visible(cell) => lines.push(ch),
                _ => lines.push_str("&nbsp;"),
            }
        }
        if color.is_some() {
            lines.push_str("</font>");
        }
        lines.push('\n');
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_only_changed_rows_as_escaped_markup() {
        let red = |ch| Cell { ch, fg: [255, 0, 0], ..Cell::default() };
        let blank = Cell::default();
        let mut cells = vec![blank; 8];
        let mut shown = cells.clone();
        cells[5] = red('<');
        cells[7] = red('b');
        assert_eq!(
            changed_rows(&cells, &mut shown, 4),
            "1\t1\t<font color=\"#ff0000\">&lt;&nbsp;b</font>\n"
        );
        assert_eq!(changed_rows(&cells, &mut shown, 4), "");
        assert_eq!(changed_rows(&vec![blank; 8], &mut shown, 4), "1\t0\t\n");
    }
}
