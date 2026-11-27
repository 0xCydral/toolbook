//! End-to-end checks of the binary: held refusal, the hostile latest reply, and JSON shape.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_toolbook")
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("toolbook-it-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create scratch dir");
    dir
}

fn write_manifest(dir: &Path, body: &str) -> PathBuf {
    let path = dir.join("tools.toml");
    std::fs::write(&path, body).expect("write manifest");
    path
}

fn run(dir: &Path, args: &[&str]) -> Output {
    Command::new(bin())
        .args(args)
        .env("TOOLBOOK_MANIFEST", dir.join("tools.toml"))
        .output()
        .expect("run toolbook")
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn update_refuses_a_held_tool_and_writes_no_record() {
    let dir = scratch("held");
    let marker = dir.join("update-ran");
    write_manifest(
        &dir,
        &format!(
            r#"
[[tool]]
name = "demo"
kind = "custom"
repo = "example/demo"
installed = "echo 1.2.3"
latest = "echo 1.2.3"
update = "touch '{}'"
hold = "maintenance window"
"#,
            marker.display()
        ),
    );

    let out = run(&dir, &["update", "demo"]);
    assert_eq!(out.status.code(), Some(3), "{}", stdout(&out));
    assert!(
        stdout(&out).contains("maintenance window"),
        "{}",
        stdout(&out)
    );
    assert!(
        !marker.exists(),
        "a held tool must not run its update command"
    );
    assert!(
        !dir.join("updates.jsonl").exists(),
        "a held tool must not append an update record"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn hostile_latest_reply_is_unknown_and_runs_nothing() {
    let pwned = Path::new("/tmp/toolbook-pwned");
    let _ = std::fs::remove_file(pwned);

    let dir = scratch("hostile");
    write_manifest(
        &dir,
        r#"
[[tool]]
name = "hostile"
kind = "custom"
repo = ""
installed = "echo 1.0.0"
latest = "echo '1.0.0; touch /tmp/toolbook-pwned'"
"#,
    );

    let out = run(&dir, &["status", "--json"]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );

    let rows: serde_json::Value = serde_json::from_str(&stdout(&out)).expect("json array");
    let row = &rows[0];
    assert_eq!(row["state"], "unknown", "{row}");
    assert_eq!(row["reason"], "bad version string", "{row}");
    assert_eq!(row["installed"], "1.0.0", "{row}");
    assert_eq!(row["latest"], "", "{row}");
    assert!(!pwned.exists(), "a hostile reply must never reach a shell");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn status_json_carries_every_field_and_filters_outdated() {
    let dir = scratch("shape");
    write_manifest(
        &dir,
        r#"
[[tool]]
name = "old"
kind = "custom"
repo = "example/old"
installed = "echo 1.0.0"
latest = "echo v2.0.0"

[[tool]]
name = "same"
kind = "custom"
repo = "example/same"
installed = "echo 3.0.0"
latest = "echo v3.0.0"
"#,
    );

    let out = run(&dir, &["status", "--json"]);
    assert_eq!(out.status.code(), Some(0));
    let rows: serde_json::Value = serde_json::from_str(&stdout(&out)).expect("json array");
    assert_eq!(rows.as_array().map(|a| a.len()), Some(2));
    for key in [
        "name",
        "kind",
        "installed",
        "latest",
        "repo",
        "state",
        "reason",
        "hold",
    ] {
        assert!(rows[0].get(key).is_some(), "missing {key} in {rows}");
    }
    assert_eq!(rows[0]["state"], "outdated", "{rows}");
    assert_eq!(rows[1]["state"], "current", "{rows}");

    let filtered = run(&dir, &["status", "--json", "--outdated"]);
    let only: serde_json::Value = serde_json::from_str(&stdout(&filtered)).expect("json array");
    assert_eq!(only.as_array().map(|a| a.len()), Some(1), "{only}");
    assert_eq!(only[0]["name"], "old", "{only}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn invalid_manifest_exits_two_naming_tool_and_field() {
    let dir = scratch("invalid");
    write_manifest(
        &dir,
        r#"
[[tool]]
name = "broken"
kind = "snap"
repo = "a/b"
"#,
    );

    let out = run(&dir, &["status"]);
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("broken"), "{err}");
    assert!(err.contains("field kind"), "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn update_unknown_name_exits_two() {
    let dir = scratch("noname");
    write_manifest(
        &dir,
        r#"
[[tool]]
name = "a"
kind = "custom"
repo = ""
installed = "echo 1"
latest = "echo 1"
"#,
    );
    let out = run(&dir, &["update", "b"]);
    assert_eq!(out.status.code(), Some(2));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_passing_update_records_from_to_and_check() {
    let dir = scratch("updateok");
    let version_file = dir.join("version");
    std::fs::write(&version_file, "1.0.0\n").expect("seed version");
    write_manifest(
        &dir,
        &format!(
            r#"
[[tool]]
name = "demo"
kind = "custom"
repo = "example/demo"
installed = "cat '{v}'"
latest = "echo 2.0.0"
update = "printf '2.0.0\n' > '{v}'"
check = "grep -q 2.0.0 '{v}'"
"#,
            v = version_file.display()
        ),
    );

    let out = run(&dir, &["update", "demo"]);
    assert_eq!(out.status.code(), Some(0), "{}", stdout(&out));

    let log = std::fs::read_to_string(dir.join("updates.jsonl")).expect("updates.jsonl");
    let lines: Vec<&str> = log.lines().collect();
    assert_eq!(lines.len(), 1, "{log}");
    let row: serde_json::Value = serde_json::from_str(lines[0]).expect("json line");
    assert_eq!(row["name"], "demo");
    assert_eq!(row["from"], "1.0.0");
    assert_eq!(row["to"], "2.0.0");
    assert_eq!(row["check"], "pass");
    let ts = row["ts"].as_str().expect("ts");
    assert!(ts.ends_with('Z') && ts.len() == 20, "{ts}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_failing_check_exits_one_and_records_fail() {
    let dir = scratch("updatefail");
    let version_file = dir.join("version");
    std::fs::write(&version_file, "1.0.0\n").expect("seed version");
    write_manifest(
        &dir,
        &format!(
            r#"
[[tool]]
name = "demo"
kind = "custom"
repo = "example/demo"
installed = "cat '{v}'"
latest = "echo 2.0.0"
update = "printf '2.0.0\n' > '{v}'"
check = "false"
"#,
            v = version_file.display()
        ),
    );

    let out = run(&dir, &["update", "demo"]);
    assert_eq!(out.status.code(), Some(1), "{}", stdout(&out));
    let log = std::fs::read_to_string(dir.join("updates.jsonl")).expect("updates.jsonl");
    let row: serde_json::Value = serde_json::from_str(log.lines().next().unwrap()).expect("json");
    assert_eq!(row["check"], "fail");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn dry_run_prints_the_command_and_runs_nothing() {
    let dir = scratch("dry");
    let marker = dir.join("update-ran");
    write_manifest(
        &dir,
        &format!(
            r#"
[[tool]]
name = "demo"
kind = "custom"
repo = ""
installed = "echo 1.0.0"
update = "touch '{0}'"

[[tool]]
name = "frozen"
kind = "custom"
repo = ""
update = "touch '{0}'"
hold = "release freeze"

[[tool]]
name = "bare"
kind = "custom"
repo = ""
"#,
            marker.display()
        ),
    );

    let out = run(&dir, &["update", "demo", "--dry-run"]);
    assert_eq!(out.status.code(), Some(0), "{}", stdout(&out));
    assert_eq!(stdout(&out), format!("$ touch '{}'\n", marker.display()));
    let out = run(&dir, &["update", "--dry-run", "demo"]);
    assert_eq!(out.status.code(), Some(0), "flag order must not matter");

    let held = run(&dir, &["update", "frozen", "--dry-run"]);
    assert_eq!(held.status.code(), Some(3));
    assert!(
        stdout(&held).contains("release freeze"),
        "{}",
        stdout(&held)
    );

    let bare = run(&dir, &["update", "bare", "--dry-run"]);
    assert_eq!(bare.status.code(), Some(1));

    assert!(!marker.exists(), "a dry run must not run the command");
    assert!(
        !dir.join("updates.jsonl").exists(),
        "a dry run must not append an update record"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn update_rejects_an_unknown_flag() {
    let dir = scratch("flag");
    write_manifest(&dir, "");
    let out = run(&dir, &["update", "demo", "--force"]);
    assert_eq!(out.status.code(), Some(2));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn piped_status_has_no_escape_bytes() {
    let dir = scratch("plain");
    write_manifest(
        &dir,
        r#"
[[tool]]
name = "old"
kind = "custom"
repo = "example/old"
installed = "echo 1.0.0"
latest = "echo 2.0.0"
"#,
    );
    let out = run(&dir, &["status"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(!out.stdout.contains(&0x1b), "{}", stdout(&out));
    assert_eq!(
        stdout(&out),
        "name  kind    installed  latest  repo         state\n\
         old   custom  1.0.0      2.0.0   example/old  outdated\n"
    );
    assert!(out.stderr.is_empty(), "no progress when stderr is piped");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn tui_needs_a_terminal() {
    let dir = scratch("tui");
    write_manifest(&dir, "");
    let out = run(&dir, &["tui"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("interactive terminal"));
    let _ = std::fs::remove_dir_all(&dir);
}
