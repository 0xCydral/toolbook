//! `update`: run one tool's update command, then its check, and record the result.

use crate::kinds;
use crate::manifest::Tool;
use crate::procmgr;
use crate::timefmt;
use crate::versions;
use std::io::Write;
use std::path::Path;
use std::time::Duration;

const UPDATE_TIMEOUT: Duration = Duration::from_secs(1800);
const CHECK_TIMEOUT: Duration = Duration::from_secs(600);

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

fn record(manifest_dir: &Path, name: &str, from: &str, to: &str, check: &str) {
    let entry = serde_json::json!({
        "ts": timefmt::now_utc_iso(),
        "name": name,
        "from": from,
        "to": to,
        "check": check,
    });
    let line = match serde_json::to_string(&entry) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("toolbook: cannot encode update record: {e}");
            return;
        }
    };
    let path = manifest_dir.join("updates.jsonl");
    match std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        Ok(mut f) => {
            if let Err(e) = writeln!(f, "{line}") {
                eprintln!("toolbook: cannot append {}: {e}", path.display());
            }
        }
        Err(e) => eprintln!("toolbook: cannot open {}: {e}", path.display()),
    }
}

/// Returns the process exit code: 0 pass or no check, 1 failed update or check, 3 held.
pub fn run(tool: &Tool, manifest_dir: &Path) -> u8 {
    if let Some(reason) = tool.hold_reason() {
        println!("{} is held: {}", tool.name, reason);
        return 3;
    }

    if let Some(note) = tool
        .notes
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        println!("note: {note}");
    }

    let Some(cmd) = kinds::update_cmd(tool) else {
        eprintln!(
            "toolbook: {} has no update command in the manifest",
            tool.name
        );
        return 1;
    };

    let from = current_version(tool);
    println!(
        "updating {} (installed: {})",
        tool.name,
        if from.is_empty() { "unknown" } else { &from }
    );
    println!("$ {cmd}");

    let out = procmgr::run(&cmd, UPDATE_TIMEOUT);
    if !out.success() {
        let body = last_lines(&out.combined(), 20);
        if !body.trim().is_empty() {
            println!("{body}");
        }
        let why = if out.timed_out {
            "timed out".to_string()
        } else {
            format!("exit {}", out.status.unwrap_or(-1))
        };
        println!("update failed ({why})");
        let to = current_version(tool);
        record(manifest_dir, &tool.name, &from, &to, "fail");
        return 1;
    }

    let to = current_version(tool);
    println!("now {}", if to.is_empty() { "unknown" } else { &to });

    let check = match tool.check_cmd() {
        Some(check_cmd) => {
            let chk = procmgr::run(check_cmd, CHECK_TIMEOUT);
            if chk.success() {
                "pass"
            } else {
                let body = last_lines(&chk.combined(), 20);
                if !body.trim().is_empty() {
                    println!("{body}");
                }
                "fail"
            }
        }
        None => "none",
    };

    record(manifest_dir, &tool.name, &from, &to, check);
    println!("check: {check}");

    if check == "fail" { 1 } else { 0 }
}
