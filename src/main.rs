//! toolbook: keep the machine's tools and their upstream versions in one manifest.

mod discover;
mod kinds;
mod manifest;
mod pretty;
mod procmgr;
mod status;
mod timefmt;
mod tui;
mod update;
mod versions;

use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const DEFAULT_MANIFEST: &str = "tools.toml";

fn manifest_path() -> PathBuf {
    match std::env::var_os("TOOLBOOK_MANIFEST") {
        Some(p) if !p.is_empty() => PathBuf::from(p),
        _ => PathBuf::from(DEFAULT_MANIFEST),
    }
}

fn load(path: &Path) -> Result<manifest::Manifest, u8> {
    match manifest::load(path) {
        Ok(m) => Ok(m),
        Err(e) => {
            eprintln!("toolbook: {e}");
            Err(2)
        }
    }
}

fn usage() {
    println!(
        "toolbook {}\n\
         \n\
         usage:\n  \
         toolbook status [--json] [--outdated]   installed vs latest for every tool\n  \
         toolbook discover                       global packages missing from the manifest\n  \
         toolbook tui                            live table; j/k move, Enter details, u update\n  \
         toolbook update <name> [--dry-run]      update one tool, then run its check\n\
         \n\
         manifest: $TOOLBOOK_MANIFEST or {DEFAULT_MANIFEST}",
        env!("CARGO_PKG_VERSION")
    );
}

fn cmd_status(args: &[String]) -> u8 {
    let mut json = false;
    let mut outdated = false;
    for arg in args {
        match arg.as_str() {
            "--json" => json = true,
            "--outdated" => outdated = true,
            other => {
                eprintln!("toolbook status: unknown argument {other}");
                return 2;
            }
        }
    }

    let path = manifest_path();
    let m = match load(&path) {
        Ok(m) => m,
        Err(code) => return code,
    };

    let mut rows = if json {
        status::collect(&m.tool)
    } else {
        pretty::collect_with_progress(&m.tool)
    };
    let summary = status::summary_parts(rows.len(), rows.iter().map(|r| r.state.as_str()));
    if outdated {
        rows.retain(|r| r.state == "outdated");
    }
    if json {
        println!("{}", status::to_json(&rows));
    } else if std::io::stdout().is_terminal() {
        pretty::print_table(&rows, &summary, pretty::color_enabled());
    } else {
        status::print_table(&rows);
    }
    0
}

fn cmd_tui(args: &[String]) -> u8 {
    if let Some(arg) = args.first() {
        eprintln!("toolbook tui: unexpected argument {arg}");
        return 2;
    }
    if !std::io::stdout().is_terminal() || !std::io::stdin().is_terminal() {
        eprintln!("toolbook tui: needs an interactive terminal");
        return 2;
    }
    let path = manifest_path();
    let m = match load(&path) {
        Ok(m) => m,
        Err(code) => return code,
    };
    match tui::run(m.tool, &path) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("toolbook tui: {e}");
            1
        }
    }
}

fn cmd_discover() -> u8 {
    let path = manifest_path();
    let m = match load(&path) {
        Ok(m) => m,
        Err(code) => return code,
    };
    for line in discover::run(&m.tool) {
        println!("{line}");
    }
    0
}

fn cmd_update(args: &[String]) -> u8 {
    let dry_run = args.iter().any(|a| a == "--dry-run");
    let names: Vec<&String> = args.iter().filter(|a| *a != "--dry-run").collect();
    if let Some(flag) = names.iter().find(|a| a.starts_with("--")) {
        eprintln!("toolbook update: unknown argument {flag}");
        return 2;
    }
    let Some(name) = names.first() else {
        eprintln!("toolbook update: a tool name is required");
        return 2;
    };
    if names.len() > 1 {
        eprintln!(
            "toolbook update: expected one tool name, got {}",
            names.len()
        );
        return 2;
    }

    let path = manifest_path();
    let m = match load(&path) {
        Ok(m) => m,
        Err(code) => return code,
    };
    let Some(tool) = m.tool.iter().find(|t| &t.name == *name) else {
        eprintln!(
            "toolbook update: no tool named {name} in {}",
            path.display()
        );
        return 2;
    };
    if dry_run {
        return update::dry_run(tool);
    }
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    update::run(tool, dir)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = match args.first().map(String::as_str) {
        None | Some("-h") | Some("--help") => {
            usage();
            0
        }
        Some("-V") | Some("--version") => {
            println!("toolbook {}", env!("CARGO_PKG_VERSION"));
            0
        }
        Some("status") => cmd_status(&args[1..]),
        Some("discover") => cmd_discover(),
        Some("tui") => cmd_tui(&args[1..]),
        Some("update") => cmd_update(&args[1..]),
        Some(other) => {
            eprintln!("toolbook: unknown command {other}");
            usage();
            2
        }
    };
    ExitCode::from(code)
}
