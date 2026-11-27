//! `status`: read the installed and latest version of every tool, in parallel.

use crate::kinds;
use crate::manifest::Tool;
use crate::procmgr;
use crate::versions;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

/// Every lookup command gets this long before it counts as `unknown`.
const LOOKUP_TIMEOUT: Duration = Duration::from_secs(20);

pub struct Row {
    pub name: String,
    pub kind: String,
    pub installed: String,
    pub latest: String,
    pub repo: String,
    pub state: String,
    pub reason: String,
    pub hold: String,
}

struct Read {
    value: String,
    error: Option<String>,
}

impl Read {
    fn ok(value: String) -> Self {
        Read { value, error: None }
    }

    fn err(message: impl Into<String>) -> Self {
        Read {
            value: String::new(),
            error: Some(message.into()),
        }
    }
}

/// Read the installed (`installed = true`) or latest version of one tool.
fn read_version(tool: &Tool, installed: bool) -> Read {
    let cmd = if installed {
        kinds::installed_cmd(tool)
    } else {
        kinds::latest_cmd(tool)
    };
    let Some(cmd) = cmd else {
        return Read::err(if installed {
            "no installed command"
        } else {
            "no latest command"
        });
    };

    let out = procmgr::run(&cmd, LOOKUP_TIMEOUT);
    if out.timed_out {
        return Read::err("timeout");
    }
    if !out.success() {
        let detail = out.first_error_line();
        return Read::err(if detail.is_empty() {
            format!("command failed (exit {})", out.status.unwrap_or(-1))
        } else {
            format!("command failed: {detail}")
        });
    }

    let raw = if installed {
        kinds::extract_installed(tool, &out.stdout)
    } else {
        kinds::extract_latest(tool, &out.stdout)
    };
    match raw {
        Ok(v) => match versions::clean(&v) {
            Some(n) => Read::ok(n),
            None => Read::err("bad version string"),
        },
        Err(e) => Read::err(e),
    }
}

pub fn row_for(tool: &Tool) -> Row {
    let installed = read_version(tool, true);
    let latest = read_version(tool, false);

    let hold = tool.hold_reason().unwrap_or("").to_string();
    let state = if !hold.is_empty() {
        "held"
    } else if installed.value.is_empty() || latest.value.is_empty() {
        "unknown"
    } else if installed.value == latest.value {
        "current"
    } else {
        "outdated"
    };
    let reason = if state == "unknown" {
        installed
            .error
            .or(latest.error)
            .unwrap_or_else(|| "version unavailable".to_string())
    } else {
        String::new()
    };

    Row {
        name: tool.name.clone(),
        kind: tool.kind.clone(),
        installed: installed.value,
        latest: latest.value,
        repo: tool.repo().to_string(),
        state: state.to_string(),
        reason,
        hold,
    }
}

/// Check every tool on its own thread and hand each row to `send` as soon as it resolves.
/// `send` gets the tool's index in `tools`.
pub fn spawn_each(tools: &[Tool], send: impl Fn(usize, Row) + Send + Sync + 'static) {
    let send = Arc::new(send);
    for (i, tool) in tools.iter().cloned().enumerate() {
        let send = Arc::clone(&send);
        std::thread::spawn(move || send(i, row_for(&tool)));
    }
}

/// Like [`spawn_each`], delivering `(index, row)` on a channel that closes when every check is done.
pub fn spawn(tools: &[Tool]) -> Receiver<(usize, Row)> {
    let (tx, rx) = mpsc::channel();
    spawn_each(tools, move |i, row| {
        let _ = tx.send((i, row));
    });
    rx
}

pub fn collect(tools: &[Tool]) -> Vec<Row> {
    let mut rows: Vec<Row> = spawn(tools).iter().map(|(_, row)| row).collect();
    rows.sort_by(|a, b| a.name.cmp(&b.name));
    rows
}

/// The one-line summary as `(text, state)` parts, e.g. `5 tools`, `2 outdated`, `1 held`.
/// `state` names the row state a part counts, or is empty for the total.
pub fn summary_parts<'a>(
    total: usize,
    states: impl Iterator<Item = &'a str>,
) -> Vec<(String, &'static str)> {
    let states: Vec<&str> = states.collect();
    let count = |s: &str| states.iter().filter(|x| **x == s).count();
    let noun = if total == 1 { "tool" } else { "tools" };
    let mut parts = vec![(format!("{total} {noun}"), "")];
    for state in ["outdated", "held", "unknown"] {
        let n = count(state);
        if n > 0 {
            parts.push((format!("{n} {state}"), state));
        }
    }
    if parts.len() == 1 && count("current") == total && total > 0 {
        parts.push(("all current".to_string(), "current"));
    }
    parts
}

pub fn to_json(rows: &[Row]) -> String {
    let arr: Vec<serde_json::Value> = rows
        .iter()
        .map(|r| {
            serde_json::json!({
                "name": r.name,
                "kind": r.kind,
                "installed": r.installed,
                "latest": r.latest,
                "repo": r.repo,
                "state": r.state,
                "reason": r.reason,
                "hold": r.hold,
            })
        })
        .collect();
    serde_json::to_string(&arr).unwrap_or_else(|_| "[]".to_string())
}

pub fn print_table(rows: &[Row]) {
    let headers = ["name", "kind", "installed", "latest", "repo", "state"];
    let mut width: Vec<usize> = headers.iter().map(|h| h.len()).collect();
    let cells: Vec<[String; 6]> = rows
        .iter()
        .map(|r| {
            [
                r.name.clone(),
                r.kind.clone(),
                dash(&r.installed),
                dash(&r.latest),
                dash(&r.repo),
                r.state.clone(),
            ]
        })
        .collect();
    for row in &cells {
        for (i, c) in row.iter().enumerate() {
            width[i] = width[i].max(c.chars().count());
        }
    }

    let line = |row: &[String; 6]| {
        let mut s = String::new();
        for (i, c) in row.iter().enumerate() {
            if i + 1 == row.len() {
                s.push_str(c);
            } else {
                s.push_str(&format!("{:<w$}", c, w = width[i] + 2));
            }
        }
        s
    };

    println!("{}", line(&headers.map(|h| h.to_string())));
    for row in &cells {
        println!("{}", line(row));
    }
}

fn dash(s: &str) -> String {
    if s.is_empty() {
        "-".to_string()
    } else {
        s.to_string()
    }
}
