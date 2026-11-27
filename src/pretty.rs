//! Terminal output for `status`: ANSI colour, live progress on stderr, and the summary line.
//! None of this runs when output is piped; `status::print_table` keeps the plain format.

use crate::manifest::Tool;
use crate::status::{self, Row};
use std::io::{IsTerminal, Write};
use std::sync::mpsc::RecvTimeoutError;
use std::time::Duration;

pub const SPINNER: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];

/// Colour is on unless `NO_COLOR` is set to a non-empty value (https://no-color.org).
pub fn color_enabled() -> bool {
    std::env::var_os("NO_COLOR").is_none_or(|v| v.is_empty())
}

fn paint(on: bool, sgr: &str, text: &str) -> String {
    if on && !text.is_empty() {
        format!("\x1b[{sgr}m{text}\x1b[0m")
    } else {
        text.to_string()
    }
}

/// ANSI colour per state: current green, outdated yellow, held blue, anything else red.
fn state_sgr(state: &str) -> &'static str {
    match state {
        "current" => "32",
        "outdated" => "33",
        "held" => "34",
        _ => "31",
    }
}

fn term_width() -> usize {
    crossterm::terminal::size().map_or(80, |(w, _)| w as usize)
}

/// Resolve every tool, drawing a one-line spinner on stderr while the lookups run.
/// With stderr piped it is just `status::collect`.
pub fn collect_with_progress(tools: &[Tool]) -> Vec<Row> {
    let mut err = std::io::stderr();
    if !err.is_terminal() {
        return status::collect(tools);
    }
    let color = color_enabled();
    let rx = status::spawn(tools);
    let mut done = vec![false; tools.len()];
    let mut rows = Vec::with_capacity(tools.len());
    let mut tick = 0;
    loop {
        let line = progress_line(tools, &done, tick, term_width().saturating_sub(1), color);
        let _ = write!(err, "\r\x1b[2K{line}");
        let _ = err.flush();
        match rx.recv_timeout(Duration::from_millis(80)) {
            Ok((i, row)) => {
                done[i] = true;
                rows.push(row);
            }
            Err(RecvTimeoutError::Timeout) => tick += 1,
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    let _ = write!(err, "\r\x1b[2K");
    let _ = err.flush();
    rows.sort_by(|a, b| a.name.cmp(&b.name));
    rows
}

/// `⠋ checking 2/5  ✓ git  ✓ gh  npm  uv  cargo`, cut to `width` columns.
fn progress_line(tools: &[Tool], done: &[bool], tick: usize, width: usize, color: bool) -> String {
    let count = done.iter().filter(|d| **d).count();
    let head = format!(
        "{} checking {count}/{}",
        SPINNER[tick % SPINNER.len()],
        tools.len()
    );
    let mut used = head.chars().count();
    let mut line = format!(
        "{} {}",
        paint(color, "36", SPINNER[tick % SPINNER.len()]),
        paint(color, "1", &format!("checking {count}/{}", tools.len()))
    );
    for (tool, done) in tools.iter().zip(done) {
        let piece = if *done {
            format!("✓ {}", tool.name)
        } else {
            tool.name.clone()
        };
        used += 2 + piece.chars().count();
        if used > width {
            break;
        }
        line.push_str("  ");
        line.push_str(&if *done {
            paint(color, "32", &piece)
        } else {
            paint(color, "2", &piece)
        });
    }
    line
}

fn pad(text: &str, width: usize) -> String {
    let n = text.chars().count();
    format!("{text}{}", " ".repeat(width.saturating_sub(n)))
}

/// What the last column says: why a tool is unknown or held, else its upstream repo.
fn detail(row: &Row) -> &str {
    match row.state.as_str() {
        "unknown" if !row.reason.is_empty() => &row.reason,
        "held" if !row.hold.is_empty() => &row.hold,
        _ => &row.repo,
    }
}

/// The coloured table plus a blank line and the summary. `summary` comes from every row,
/// so `status --outdated` still reports the whole manifest.
pub fn print_table(rows: &[Row], summary: &[(String, &'static str)], color: bool) {
    let dash = |s: &str| {
        if s.is_empty() {
            "-".to_string()
        } else {
            s.to_string()
        }
    };
    let headers = ["name", "kind", "installed", "latest", "state"];
    let cells: Vec<[String; 5]> = rows
        .iter()
        .map(|r| {
            [
                r.name.clone(),
                r.kind.clone(),
                dash(&r.installed),
                dash(&r.latest),
                r.state.clone(),
            ]
        })
        .collect();
    let mut width: Vec<usize> = headers.iter().map(|h| h.len()).collect();
    for row in &cells {
        for (w, c) in width.iter_mut().zip(row) {
            *w = (*w).max(c.chars().count());
        }
    }

    let mut head = String::new();
    for (h, w) in headers.iter().zip(&width) {
        head.push_str(&paint(color, "2", &pad(h, w + 2)));
    }
    head.push_str(&paint(color, "2", "detail"));
    println!("{head}");

    for (row, cell) in rows.iter().zip(&cells) {
        let mut line = String::new();
        line.push_str(&paint(color, "1", &cell[0]));
        line.push_str(&" ".repeat(width[0] + 2 - cell[0].chars().count()));
        line.push_str(&paint(color, "2", &cell[1]));
        line.push_str(&" ".repeat(width[1] + 2 - cell[1].chars().count()));
        line.push_str(&pad(&cell[2], width[2] + 2));
        let latest_sgr = if row.state == "outdated" { "33" } else { "" };
        line.push_str(&paint(
            color && !latest_sgr.is_empty(),
            latest_sgr,
            &cell[3],
        ));
        line.push_str(&" ".repeat(width[3] + 2 - cell[3].chars().count()));
        line.push_str(&paint(color, state_sgr(&row.state), &cell[4]));
        line.push_str(&" ".repeat(width[4] + 2 - cell[4].chars().count()));
        line.push_str(&paint(color, "2", detail(row)));
        println!("{line}");
    }

    let parts: Vec<String> = summary
        .iter()
        .map(|(text, state)| match *state {
            "" => paint(color, "1", text),
            s => paint(color, state_sgr(s), text),
        })
        .collect();
    println!("\n{}", parts.join(&paint(color, "2", " · ")));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tool(name: &str) -> Tool {
        Tool {
            name: name.into(),
            kind: "custom".into(),
            package: None,
            repo: Some(String::new()),
            path: None,
            installed: None,
            latest: None,
            update: None,
            check: None,
            hold: None,
            notes: None,
        }
    }

    #[test]
    fn progress_line_counts_and_marks_finished_tools() {
        let tools = [tool("git"), tool("uv"), tool("npm")];
        let line = progress_line(&tools, &[true, false, false], 0, 80, false);
        assert_eq!(line, "⠋ checking 1/3  ✓ git  uv  npm");
    }

    #[test]
    fn progress_line_is_cut_to_the_width() {
        let tools = [tool("alpha"), tool("bravo"), tool("charlie")];
        let line = progress_line(&tools, &[false; 3], 1, 30, false);
        assert!(line.chars().count() <= 30, "{line}");
        assert!(line.contains("alpha"), "{line}");
        assert!(!line.contains("charlie"), "{line}");
    }

    #[test]
    fn paint_adds_nothing_when_colour_is_off() {
        assert_eq!(paint(false, "32", "current"), "current");
        assert_eq!(paint(true, "32", "current"), "\x1b[32mcurrent\x1b[0m");
    }
}
