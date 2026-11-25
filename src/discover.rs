//! `discover`: globally installed packages that the manifest does not cover.

use crate::kinds;
use crate::manifest::Tool;
use crate::procmgr;
use std::time::Duration;

const LIST_TIMEOUT: Duration = Duration::from_secs(60);

fn parse(kind: &str, stdout: &str) -> Vec<(String, String)> {
    match kind {
        "npm" => kinds::parse_npm_ls(stdout).unwrap_or_default(),
        "bun" => kinds::parse_bun_ls(stdout),
        "uv" => kinds::parse_uv_list(stdout),
        "cargo" => kinds::parse_cargo_list(stdout),
        _ => Vec::new(),
    }
}

/// A manifest package covers itself, and a scoped package covers its `scope/name-*` family,
/// because one tool can ship dozens of packages in the same scope.
pub fn covered(tools: &[Tool], package: &str) -> bool {
    tools.iter().any(|t| {
        let p = t.package();
        if p.is_empty() {
            return false;
        }
        if p == package {
            return true;
        }
        p.starts_with('@') && package.starts_with(&format!("{p}-"))
    })
}

pub fn run(tools: &[Tool]) -> Vec<String> {
    let sources = [
        ("npm", "npm ls -g --json --depth=0"),
        ("bun", "bun pm ls -g"),
        ("uv", "uv tool list"),
        ("cargo", "cargo install --list"),
    ];

    let mut found = Vec::new();
    for (kind, cmd) in sources {
        let out = procmgr::run(cmd, LIST_TIMEOUT);
        if !out.success() {
            eprintln!("toolbook: {kind} list failed, skipped");
            continue;
        }
        for (package, version) in parse(kind, &out.stdout) {
            if !covered(tools, &package) {
                found.push(format!("{kind} {package} {version}"));
            }
        }
    }
    found.sort();
    found.dedup();
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::Tool;

    fn tool(package: &str) -> Tool {
        Tool {
            name: package.to_string(),
            kind: "bun".into(),
            package: Some(package.to_string()),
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
    fn scoped_family_is_covered() {
        let tools = vec![tool("@example/cli")];
        assert!(covered(&tools, "@example/cli"));
        assert!(covered(&tools, "@example/cli-extra"));
        assert!(!covered(&tools, "@example/other"));
        assert!(!covered(&tools, "command-code"));
    }

    #[test]
    fn unscoped_package_does_not_cover_its_namesake() {
        let tools = vec![tool("npm")];
        assert!(covered(&tools, "npm"));
        assert!(!covered(&tools, "npm-check-updates"));
    }
}
