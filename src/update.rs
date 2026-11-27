//! `update`: run one tool's update command, then its check, and record the result.

use crate::kinds;
use crate::manifest::Tool;
use crate::procmgr::{self, CmdOut};
use crate::timefmt;
use crate::versions;
use std::io::Write;
use std::path::Path;
use std::time::Duration;

const UPDATE_TIMEOUT: Duration = Duration::from_secs(1800);
const CHECK_TIMEOUT: Duration = Duration::from_secs(600);

/// Where a line of progress goes: the normal stream or the error stream.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Out,
    Err,
}

/// What `update` would do for one tool.
#[derive(Debug, PartialEq, Eq)]
pub enum Plan {
    /// The tool is on hold; the update command must not run.
    Held(String),
    /// The manifest and the kind's defaults give no update command.
    NoCommand,
    /// The command line that would run.
    Run(String),
}

pub fn plan(tool: &Tool) -> Plan {
    if let Some(reason) = tool.hold_reason() {
        return Plan::Held(reason.to_string());
    }
    match kinds::update_cmd(tool) {
        Some(cmd) => Plan::Run(cmd),
        None => Plan::NoCommand,
    }
}

pub fn held_line(tool: &Tool, reason: &str) -> String {
    format!("{} is held: {}", tool.name, reason)
}

pub fn no_command_line(tool: &Tool) -> String {
    format!(
        "toolbook: {} has no update command in the manifest",
        tool.name
    )
}

fn current_version(tool: &Tool) -> String {
    let Some(cmd) = kinds::installed_cmd(tool) else {
        return String::new();
    };
    let out = procmgr::run(&cmd, Duration::from_secs(20));
    if !out.success() {
        return String::new();
    }
    match kinds::extract_installed(tool, &out.stdout) {
        Ok(v) => versions::clean(&v).unwrap_or_default(),
        Err(_) => String::new(),
    }
}

fn last_lines(text: &str, n: usize) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let start = lines.len().saturating_sub(n);
    lines[start..].join("\n")
}

fn record(
    manifest_dir: &Path,
    name: &str,
    from: &str,
    to: &str,
    check: &str,
) -> Result<(), String> {
    let entry = serde_json::json!({
        "ts": timefmt::now_utc_iso(),
        "name": name,
        "from": from,
        "to": to,
        "check": check,
    });
    let line = serde_json::to_string(&entry)
        .map_err(|e| format!("toolbook: cannot encode update record: {e}"))?;
    let path = manifest_dir.join("updates.jsonl");
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|e| format!("toolbook: cannot open {}: {e}", path.display()))?;
    writeln!(file, "{line}").map_err(|e| format!("toolbook: cannot append {}: {e}", path.display()))
}

/// `update <name> --dry-run`: print the command line and run nothing. Same exit codes as `run`.
pub fn dry_run(tool: &Tool) -> u8 {
    match plan(tool) {
        Plan::Held(reason) => {
            println!("{}", held_line(tool, &reason));
            3
        }
        Plan::NoCommand => {
            eprintln!("{}", no_command_line(tool));
            1
        }
        Plan::Run(cmd) => {
            println!("$ {cmd}");
            0
        }
    }
}

/// Returns the process exit code: 0 pass or no check, 1 failed update or check, 3 held.
pub fn run(tool: &Tool, manifest_dir: &Path) -> u8 {
    execute(
        tool,
        manifest_dir,
        &mut |level, line| match level {
            Level::Out => println!("{line}"),
            Level::Err => eprintln!("{line}"),
        },
        false,
    )
}

/// The update, line by line through `say`. With `live`, the update and check commands'
/// output is streamed as it arrives; without it, only the tail of a failed command is shown.
pub fn execute(
    tool: &Tool,
    manifest_dir: &Path,
    say: &mut dyn FnMut(Level, &str),
    live: bool,
) -> u8 {
    let cmd = match plan(tool) {
        Plan::Held(reason) => {
            say(Level::Out, &held_line(tool, &reason));
            return 3;
        }
        Plan::NoCommand => None,
        Plan::Run(cmd) => Some(cmd),
    };

    if let Some(note) = tool
        .notes
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        say(Level::Out, &format!("note: {note}"));
    }

    let Some(cmd) = cmd else {
        say(Level::Err, &no_command_line(tool));
        return 1;
    };

    let from = current_version(tool);
    say(
        Level::Out,
        &format!(
            "updating {} (installed: {})",
            tool.name,
            if from.is_empty() { "unknown" } else { &from }
        ),
    );
    say(Level::Out, &format!("$ {cmd}"));

    let run_cmd = |cmd: &str, timeout: Duration, say: &mut dyn FnMut(Level, &str)| -> CmdOut {
        if live {
            procmgr::run_lines(cmd, timeout, &mut |l| say(Level::Out, l))
        } else {
            procmgr::run(cmd, timeout)
        }
    };
    let tail = |out: &CmdOut, say: &mut dyn FnMut(Level, &str)| {
        if live {
            return; // already streamed
        }
        let body = last_lines(&out.combined(), 20);
        if !body.trim().is_empty() {
            say(Level::Out, &body);
        }
    };

    let out = run_cmd(&cmd, UPDATE_TIMEOUT, say);
    if !out.success() {
        tail(&out, say);
        let why = if out.timed_out {
            "timed out".to_string()
        } else {
            format!("exit {}", out.status.unwrap_or(-1))
        };
        say(Level::Out, &format!("update failed ({why})"));
        let to = current_version(tool);
        if let Err(e) = record(manifest_dir, &tool.name, &from, &to, "fail") {
            say(Level::Err, &e);
        }
        return 1;
    }

    let to = current_version(tool);
    say(
        Level::Out,
        &format!("now {}", if to.is_empty() { "unknown" } else { &to }),
    );

    let check = match tool.check_cmd() {
        Some(check_cmd) => {
            let chk = run_cmd(check_cmd, CHECK_TIMEOUT, say);
            if chk.success() {
                "pass"
            } else {
                tail(&chk, say);
                "fail"
            }
        }
        None => "none",
    };

    if let Err(e) = record(manifest_dir, &tool.name, &from, &to, check) {
        say(Level::Err, &e);
    }
    say(Level::Out, &format!("check: {check}"));

    if check == "fail" { 1 } else { 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tool(update: Option<&str>, hold: Option<&str>) -> Tool {
        Tool {
            name: "demo".into(),
            kind: "custom".into(),
            package: None,
            repo: Some(String::new()),
            path: None,
            installed: Some("echo 1.0.0".into()),
            latest: None,
            update: update.map(str::to_string),
            check: None,
            hold: hold.map(str::to_string),
            notes: None,
        }
    }

    #[test]
    fn plan_names_the_command_the_hold_or_the_gap() {
        assert_eq!(
            plan(&tool(Some("make up"), None)),
            Plan::Run("make up".into())
        );
        assert_eq!(
            plan(&tool(Some("make up"), Some("freeze"))),
            Plan::Held("freeze".into())
        );
        assert_eq!(plan(&tool(None, None)), Plan::NoCommand);
    }

    #[test]
    fn live_execution_streams_output_and_checks_in_order() {
        let dir = std::env::temp_dir().join(format!("toolbook-unit-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let t = tool(Some("echo one; echo two"), None);
        let mut lines = Vec::new();
        let code = execute(&t, &dir, &mut |_, l| lines.push(l.to_string()), true);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(code, 0, "{lines:?}");
        let at = |s: &str| lines.iter().position(|l| l == s);
        assert!(at("$ echo one; echo two") < at("one"), "{lines:?}");
        assert!(at("one") < at("two"), "{lines:?}");
        assert!(at("two") < at("check: none"), "{lines:?}");
    }
}
