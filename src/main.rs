//! toolbook: keep the machine's tools and their upstream versions in one manifest.

mod discover;
mod kinds;
mod manifest;
mod procmgr;
mod status;
mod timefmt;
mod update;
mod versions;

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
         toolbook update <name>                  update one tool, then run its check\n\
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

    let mut rows = status::collect(&m.tool);
    if outdated {
        rows.retain(|r| r.state == "outdated");
    }
    if json {
        println!("{}", status::to_json(&rows));
    } else {
        status::print_table(&rows);
    }
    0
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
    let Some(name) = args.first() else {
        eprintln!("toolbook update: a tool name is required");
        return 2;
    };
    if args.len() > 1 {
        eprintln!(
            "toolbook update: expected one tool name, got {}",
            args.len()
        );
        return 2;
    }

    let path = manifest_path();
    let m = match load(&path) {
        Ok(m) => m,
        Err(code) => return code,
    };
    let Some(tool) = m.tool.iter().find(|t| &t.name == name) else {
        eprintln!(
            "toolbook update: no tool named {name} in {}",
            path.display()
        );
        return 2;
    };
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
        Some("update") => cmd_update(&args[1..]),
        Some(other) => {
            eprintln!("toolbook: unknown command {other}");
            usage();
            2
        }
    };
    ExitCode::from(code)
}
