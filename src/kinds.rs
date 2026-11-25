//! Per-kind defaults and the parsers for each package manager's listing.

use crate::manifest::Tool;

pub const KINDS: [&str; 7] = [
    "npm",
    "bun",
    "uv",
    "cargo",
    "github-release",
    "git",
    "custom",
];

pub fn is_known_kind(kind: &str) -> bool {
    KINDS.contains(&kind)
}

/// Kinds whose `installed` default is package-manager metadata, not a plain version string.
pub fn needs_package(kind: &str) -> bool {
    matches!(kind, "npm" | "bun" | "uv" | "cargo")
}

fn sq(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

fn nonempty(s: &Option<String>) -> Option<&str> {
    match s.as_deref().map(str::trim) {
        Some(v) if !v.is_empty() => Some(v),
        _ => None,
    }
}

pub fn installed_cmd(tool: &Tool) -> Option<String> {
    if let Some(cmd) = nonempty(&tool.installed) {
        return Some(cmd.to_string());
    }
    match tool.kind.as_str() {
        "npm" => Some("npm ls -g --json --depth=0".to_string()),
        "bun" => Some("bun pm ls -g".to_string()),
        "uv" => Some("uv tool list".to_string()),
        "cargo" => Some("cargo install --list".to_string()),
        "git" => Some(format!(
            "git -C {} rev-parse --short=12 HEAD",
            sq(tool.path())
        )),
        _ => None,
    }
}

pub fn latest_cmd(tool: &Tool) -> Option<String> {
    if let Some(cmd) = nonempty(&tool.latest) {
        return Some(cmd.to_string());
    }
    match tool.kind.as_str() {
        "npm" | "bun" => Some(format!("npm view {} version", tool.package())),
        "uv" => Some(format!(
            "curl -fsS https://pypi.org/pypi/{}/json",
            tool.package()
        )),
        "cargo" => Some(format!(
            "curl -fsS -A toolbook https://crates.io/api/v1/crates/{}",
            tool.package()
        )),
        "github-release" => Some(format!(
            "gh api repos/{}/releases/latest --jq .tag_name",
            tool.repo()
        )),
        "git" => Some(format!("git -C {} ls-remote origin HEAD", sq(tool.path()))),
        _ => None,
    }
}

pub fn update_cmd(tool: &Tool) -> Option<String> {
    if let Some(cmd) = tool.update_cmd() {
        return Some(cmd.to_string());
    }
    match tool.kind.as_str() {
        "npm" => Some(format!("npm install -g {}@latest", tool.package())),
        "bun" => Some(format!("bun add -g {}@latest", tool.package())),
        "uv" => Some(format!("uv tool upgrade {}", tool.package())),
        "git" => Some(format!("git -C {} pull --ff-only", sq(tool.path()))),
        _ => None,
    }
}

fn first_line(text: &str) -> String {
    text.lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("")
        .to_string()
}

fn lookup(entries: &[(String, String)], package: &str) -> Result<String, String> {
    entries
        .iter()
        .find(|(name, _)| name == package)
        .map(|(_, v)| v.clone())
        .ok_or_else(|| "not installed".to_string())
}

/// Turn an `installed` command's raw stdout into a version string.
pub fn extract_installed(tool: &Tool, stdout: &str) -> Result<String, String> {
    if nonempty(&tool.installed).is_some() {
        return Ok(first_line(stdout));
    }
    match tool.kind.as_str() {
        "npm" => lookup(&parse_npm_ls(stdout)?, tool.package()),
        "bun" => lookup(&parse_bun_ls(stdout), tool.package()),
        "uv" => lookup(&parse_uv_list(stdout), tool.package()),
        "cargo" => lookup(&parse_cargo_list(stdout), tool.package()),
        "git" => Ok(first_line(stdout)),
        _ => Err("no installed command".to_string()),
    }
}

/// Turn a `latest` command's raw stdout into a version string.
pub fn extract_latest(tool: &Tool, stdout: &str) -> Result<String, String> {
    if nonempty(&tool.latest).is_some() {
        return Ok(first_line(stdout));
    }
    match tool.kind.as_str() {
        "uv" => {
            let v: serde_json::Value =
                serde_json::from_str(stdout).map_err(|_| "bad registry reply".to_string())?;
            v["info"]["version"]
                .as_str()
                .map(str::to_string)
                .ok_or_else(|| "no version in registry reply".to_string())
        }
        "cargo" => {
            let v: serde_json::Value =
                serde_json::from_str(stdout).map_err(|_| "bad registry reply".to_string())?;
            v["crate"]["max_stable_version"]
                .as_str()
                .map(str::to_string)
                .ok_or_else(|| "no version in registry reply".to_string())
        }
        "git" => Ok(first_line(stdout).chars().take(12).collect()),
        _ => {
            let line = first_line(stdout);
            if line.is_empty() || line == "null" {
                Err("empty reply".to_string())
            } else {
                Ok(line)
            }
        }
    }
}

pub fn parse_npm_ls(stdout: &str) -> Result<Vec<(String, String)>, String> {
    let v: serde_json::Value =
        serde_json::from_str(stdout).map_err(|_| "bad npm ls reply".to_string())?;
    let mut out = Vec::new();
    if let Some(deps) = v.get("dependencies").and_then(|d| d.as_object()) {
        for (name, meta) in deps {
            if let Some(version) = meta.get("version").and_then(|x| x.as_str()) {
                out.push((name.clone(), version.to_string()));
            }
        }
    }
    Ok(out)
}

pub fn parse_bun_ls(stdout: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for line in stdout.lines() {
        let rest = match line
            .strip_prefix("├── ")
            .or_else(|| line.strip_prefix("└── "))
        {
            Some(r) => r.trim(),
            None => continue,
        };
        if let Some(at) = rest.rfind('@') {
            if at > 0 {
                let (name, ver) = rest.split_at(at);
                out.push((name.to_string(), ver[1..].to_string()));
            }
        }
    }
    out
}

pub fn parse_uv_list(stdout: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for line in stdout.lines() {
        if line.starts_with(' ') || line.starts_with('-') || line.trim().is_empty() {
            continue;
        }
        let mut parts = line.split_whitespace();
        if let (Some(name), Some(ver)) = (parts.next(), parts.next()) {
            out.push((name.to_string(), ver.trim_start_matches('v').to_string()));
        }
    }
    out
}

pub fn parse_cargo_list(stdout: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for line in stdout.lines() {
        if line.starts_with(' ') || !line.trim_end().ends_with(':') {
            continue;
        }
        let mut parts = line.trim_end_matches(':').split_whitespace();
        if let (Some(name), Some(ver)) = (parts.next(), parts.next()) {
            if let Some(v) = ver.strip_prefix('v') {
                out.push((name.to_string(), v.to_string()));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const NPM: &str = include_str!("../tests/fixtures/npm_ls.json");
    const BUN: &str = include_str!("../tests/fixtures/bun_ls.txt");
    const UV: &str = include_str!("../tests/fixtures/uv_list.txt");
    const CARGO: &str = include_str!("../tests/fixtures/cargo_list.txt");
    const PYPI: &str = include_str!("../tests/fixtures/pypi.json");
    const CRATES: &str = include_str!("../tests/fixtures/crates.json");

    fn tool(kind: &str, package: &str) -> Tool {
        Tool {
            name: "t".into(),
            kind: kind.into(),
            package: Some(package.into()),
            repo: Some("a/b".into()),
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
    fn npm_parser_reads_every_dependency() {
        let entries = parse_npm_ls(NPM).unwrap();
        assert_eq!(entries.len(), 4);
        assert_eq!(lookup(&entries, "npm").unwrap(), "11.0.0");
        assert_eq!(lookup(&entries, "@example/cli").unwrap(), "1.2.3");
    }

    #[test]
    fn bun_parser_reads_top_level_entries() {
        let entries = parse_bun_ls(BUN);
        assert_eq!(entries.len(), 6);
        assert_eq!(lookup(&entries, "@example/cli").unwrap(), "1.2.3");
        assert_eq!(lookup(&entries, "typescript").unwrap(), "5.8.3");
        assert_eq!(lookup(&entries, "npm").unwrap(), "11.0.0");
    }

    #[test]
    fn uv_parser_skips_binary_lines() {
        let entries = parse_uv_list(UV);
        assert_eq!(entries.len(), 5);
        assert_eq!(lookup(&entries, "ruff").unwrap(), "0.14.0");
        assert_eq!(lookup(&entries, "yt-dlp").unwrap(), "2026.10.26");
    }

    #[test]
    fn cargo_parser_reads_version_blocks() {
        let entries = parse_cargo_list(CARGO);
        assert_eq!(entries.len(), 5);
        assert_eq!(lookup(&entries, "cargo-audit").unwrap(), "0.21.2");
        assert_eq!(lookup(&entries, "sccache").unwrap(), "0.10.0");
    }

    #[test]
    fn extraction_by_kind() {
        assert_eq!(
            extract_installed(&tool("npm", "npm"), NPM).unwrap(),
            "11.0.0"
        );
        assert_eq!(
            extract_installed(&tool("bun", "@example/cli"), BUN).unwrap(),
            "1.2.3"
        );
        assert_eq!(
            extract_installed(&tool("uv", "ruff"), UV).unwrap(),
            "0.14.0"
        );
        assert_eq!(
            extract_installed(&tool("cargo", "xwin"), CARGO).unwrap(),
            "0.10.0"
        );
        assert_eq!(
            extract_installed(&tool("npm", "missing"), NPM).unwrap_err(),
            "not installed"
        );
    }

    #[test]
    fn registry_json_extraction() {
        let mut uv = tool("uv", "ruff");
        assert_eq!(extract_latest(&uv, PYPI).unwrap(), "0.14.0");
        let mut krate = tool("cargo", "xwin");
        assert_eq!(extract_latest(&krate, CRATES).unwrap(), "0.10.0");
        // an override is read as plain text, never parsed as JSON
        uv.latest = Some("echo 1.2.3".into());
        assert_eq!(extract_latest(&uv, "1.2.3\n").unwrap(), "1.2.3");
        krate.latest = Some("true".into());
        assert_eq!(extract_latest(&krate, "v9.9.9").unwrap(), "v9.9.9");
    }

    #[test]
    fn custom_and_git_are_bare_versions() {
        let mut t = tool("custom", "");
        t.installed = Some("demo --version".into());
        t.latest = Some("npm view example version".into());
        assert_eq!(
            extract_installed(&t, "2.1.3 (Demo Tool)\n").unwrap(),
            "2.1.3 (Demo Tool)"
        );

        let mut g = tool("git", "");
        g.path = Some("/tmp/repo".into());
        assert_eq!(
            extract_installed(&g, "abc123def456\n").unwrap(),
            "abc123def456"
        );
        assert_eq!(
            extract_latest(&g, "abc123def4567890\tHEAD\n").unwrap(),
            "abc123def456"
        );
    }

    #[test]
    fn defaults_per_kind() {
        let mut t = tool("npm", "nx");
        assert_eq!(latest_cmd(&t).unwrap(), "npm view nx version");
        assert_eq!(update_cmd(&t).unwrap(), "npm install -g nx@latest");

        t.kind = "bun".into();
        assert_eq!(update_cmd(&t).unwrap(), "bun add -g nx@latest");

        t.kind = "uv".into();
        assert_eq!(update_cmd(&t).unwrap(), "uv tool upgrade nx");
        assert!(latest_cmd(&t).unwrap().contains("pypi.org/pypi/nx/json"));

        t.kind = "cargo".into();
        assert!(
            latest_cmd(&t)
                .unwrap()
                .contains("crates.io/api/v1/crates/nx")
        );
        assert!(update_cmd(&t).is_none(), "cargo has no default update");

        t.kind = "github-release".into();
        assert_eq!(
            latest_cmd(&t).unwrap(),
            "gh api repos/a/b/releases/latest --jq .tag_name"
        );

        t.kind = "git".into();
        t.path = Some("/srv/x".into());
        assert_eq!(
            installed_cmd(&t).unwrap(),
            "git -C '/srv/x' rev-parse --short=12 HEAD"
        );
        assert_eq!(update_cmd(&t).unwrap(), "git -C '/srv/x' pull --ff-only");
    }
}
