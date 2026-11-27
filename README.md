<div align="center">

<h1><picture>
  <source media="(prefers-color-scheme: dark) and (max-width: 600px)" srcset="docs/assets/banner-mobile-dark.svg">
  <source media="(max-width: 600px)" srcset="docs/assets/banner-mobile.svg">
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/banner-dark.svg">
  <img src="docs/assets/banner.svg" alt="toolbook banner with a version board comparing installed and upstream release states" width="1600" style="width:100%;max-width:1600px;height:auto">
</picture></h1>

**One manifest for the command-line tools you install: see which ones are behind their upstream release, and update one when you choose.**

<a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-blue?style=for-the-badge" alt="License MIT"></a>
<img src="https://img.shields.io/badge/Rust-1.88%2B-DEA584?style=for-the-badge&logo=rust&logoColor=white" alt="Rust 1.88 or newer">
<img src="https://img.shields.io/badge/Platform-Linux-FCC624?style=for-the-badge&logo=linux&logoColor=black" alt="Platform: Linux, the one CI runs on">
<a href="https://github.com/0xCydral/toolbook/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/0xCydral/toolbook/ci.yml?style=for-the-badge&label=CI" alt="CI status"></a>
<img src="https://img.shields.io/badge/Status-alpha-orange?style=for-the-badge" alt="Status: alpha">

</div>

> [!WARNING]
> toolbook is alpha. The manifest format and the command output may change. Windows is not supported.

**Users:** [What this is](#what-this-is) · [Status](#status) · [How it works](#how-it-works) · [What you need](#what-you-need) · [Install](#install) · [Run it](#run-it) · [Manifest](#manifest) · [Interactive mode](#interactive-mode) · [Configuration](#configuration) · [Security](#security) · [Troubleshooting and FAQ](#troubleshooting-and-faq) · [Contributing](#contributing) · [Legal](#legal)

**Developers:** [For developers](#for-developers)

## What this is

You list the tools you care about in one TOML file. toolbook asks each tool for its installed version, asks the registry, GitHub or the git remote for the latest one, and tells you which tools are behind. A tool is `current`, `outdated`, `held` or `unknown`.

It is not a package manager. It does not choose how a tool is installed. You write down where each version comes from, or pick a kind (`npm`, `bun`, `uv`, `cargo`, `github-release`, `git`, `custom`) that fills in the usual commands. `update` changes one tool at a time, runs an optional check afterwards and records the result.

Three ways to read the result: a table, JSON (`--json`), and a live interactive view (`toolbook tui`).

> [!IMPORTANT]
> The manifest is trusted. toolbook runs the commands you write in it through `sh -c`. Read a manifest from someone else before you run it.

<p align="center"><a href="docs/assets/demo.gif"><picture>
  <source media="(prefers-reduced-motion: reduce)" srcset="docs/assets/demo-poster.png">
  <img src="docs/assets/demo.gif" alt="Recording of toolbook: a coloured status table for six tools, then the interactive view filling in live, a detail pane for jq, an outdated-only filter, an update prompt for npm that is declined, and a held tool refusing with its reason" width="1040">
</picture></a></p>

The recording runs `toolbook status`, then `toolbook tui`, against a manifest of six tools: cargo, gh, jq, npm, rg and uv. It opens the detail pane for jq, filters to outdated tools, declines an update for npm and shows uv, a held tool, refusing with its reason. It is a [vhs](https://github.com/charmbracelet/vhs) recording of a live run, made with `vhs docs/demo.tape`. Live results change with upstream releases.

## Status

Alpha. Every command runs end to end and has tests. The tests use fixtures and temporary manifests, so they do not contact a registry.

| Area | State |
|---|---|
| `status` (table and `--json`) | Works. Covered by unit tests and CLI tests. |
| `tui` | Works. Key handling and rendering have tests. |
| `update` and `update --dry-run` | Works. Held tools refuse and every update is recorded. |
| `discover` | Works for npm, Bun, uv and Cargo. It skips a manager that is missing or fails. |
| Version comparison | Equality only. There is no semantic-version ordering. |
| Platforms | Unix-like systems with `sh`. CI runs Ubuntu only. Windows is not supported. |

## How it works

<p align="center"><img src="docs/how-it-works.svg" alt="Flow diagram: the manifest lists the tools; each tool gets a thread that reads the installed version and then runs the upstream lookup; the versions are cleaned and compared into current, outdated, held or unknown; the result is shown as a status table, JSON or the interactive view; a separate update path checks the hold, runs the update command and its check, and records the result." width="880"></p>

1. **Read the manifest.** Each `[[tool]]` is validated: names are unique, the kind is known, and the kind's required fields are present.
2. **Look up both versions.** `status` starts one thread per tool, so every tool resolves at once. Inside a thread, the installed command runs first and the upstream lookup second. Each has a 20 second timeout.
3. **Clean and compare.** Each reply is trimmed, one leading `v` is dropped, and only ASCII letters, digits and `.`, `+`, `_`, `-` pass, up to 64 characters. A tool with a `hold` is `held`. A missing or invalid version makes it `unknown`. Equal versions are `current` and any other pair is `outdated`.
4. **Show it.** A table, JSON, or the live view.
5. **Update on request.** `update NAME` refuses a held tool, runs the update command, runs the optional check and appends a record to `updates.jsonl`.

## What you need

| | |
|---|---|
| **OS** | Linux. CI runs Ubuntu. Another Unix-like system with `sh` should work, but CI does not run one. Windows is not supported: the command runner and the install script need `sh`. |
| **Toolchain** | Rust 1.88 or newer to build from source. The crate uses edition 2024. |
| **Tools you track** | Each package manager or tool your manifest names. The default lookups use `npm`, `bun`, `uv`, `cargo`, `curl`, `gh` and `git`, depending on the kinds you use. |
| **Network** | Registry and GitHub access for the lookups. [Legal](#legal) lists every host. |
| **Terminal** | Needed for `tui` only. `status`, `discover` and `update` work without one. |
| **Disk** | One manifest file. `updates.jsonl` appears beside it after the first update. |

## Install

There is no release yet. Build from a source checkout and copy the binary into `~/.local/bin`:

```sh
cargo build --release
./install.sh
```

Make sure `~/.local/bin` is on your `PATH`. To choose another directory, give an absolute path:

```sh
TOOLBOOK_INSTALL_DIR="$HOME/bin" ./install.sh
```

The script copies the release binary you just built. It does not download anything, run a remote installer or ask for elevated rights.

## Run it

The repository includes a generic [`tools.toml`](tools.toml). Edit its `path` value and remove the tools you do not use. Run commands from the repository root, or set `TOOLBOOK_MANIFEST` to your manifest path.

```text
toolbook status [--json] [--outdated]
toolbook discover
toolbook tui
toolbook update <name> [--dry-run]
toolbook --help
toolbook --version
```

```sh
# Compare every configured tool with its latest upstream version.
toolbook status

# Show only outdated tools.
toolbook status --outdated

# Produce machine-readable output.
toolbook status --json

# Open the live view: rows fill in as each lookup finishes.
toolbook tui

# List global packages that have no manifest entry.
toolbook discover

# Print the command an update would run, without running it.
toolbook update npm --dry-run

# Update one tool, then run its optional check.
toolbook update npm
```

### Reading the output

On a terminal, `status` prints a coloured table with a detail column and a summary line, and shows progress on stderr while the lookups run. Piped output and `--json` keep a plain format. `--outdated` filters the rows, and the summary line still counts every tool.

A piped `status` prints this. It comes from a manifest of three `custom` tools that use `echo`, so nothing leaves the machine:

```text
name    kind    installed  latest  repo        state
broken  custom  1.0.0      -       -           unknown
demo    custom  1.0.0      1.1.0   owner/demo  outdated
pinned  custom  2.0.0      2.0.0   -           held
```

`--json` prints one array with one object per tool. Each object has `name`, `kind`, `installed`, `latest`, `repo`, `state`, `reason` and `hold`. The `reason` field says why a tool is `unknown`, and `hold` carries the hold text. This is the `demo` entry from the table above:

```json
{"hold":"","installed":"1.0.0","kind":"custom","latest":"1.1.0","name":"demo","reason":"","repo":"owner/demo","state":"outdated"}
```

`update` prints what it does, one line at a time: `updating NAME (installed: X)`, the command as `$ <command>`, `now Y`, then `check: pass`, `check: fail` or `check: none`. A `notes` field is printed first as `note: ...`.

### Exit codes

| Command | Code | Meaning |
|---|---:|---|
| `status`, `discover` | `0` | Ran. Failed lookups appear as `unknown`, not as an error. |
| `status`, `discover`, `update`, `tui` | `2` | Invalid manifest. The message names the tool and the field. |
| `status`, `update`, `tui` | `2` | Unknown argument. `update` also exits `2` for a missing or unknown tool name. |
| `update` | `0` | The update succeeded, and the check passed or there is none. |
| `update` | `1` | The update failed, timed out, or has no command, or the check failed. |
| `update` | `3` | The tool is held. |
| `tui` | `2` | Standard input or output is not a terminal. |
| `tui` | `1` | The interface hit an error. |

`update --dry-run` uses the same codes and runs nothing.

## Manifest

Each tool is a `[[tool]]` table. Names must be unique.

| Field | Required | Meaning |
|---|---|---|
| `name` | Yes | Unique label used by `update`. |
| `kind` | Yes | One of the supported kinds below. |
| `package` | For `npm`, `bun`, `uv`, `cargo` | Registry package name. |
| `repo` | Yes | GitHub `owner/name`, or `""` when there is no repository. |
| `path` | For `git` | Local checkout path. |
| `installed` | No | Override the command that reports the installed version. |
| `latest` | No | Override the command or registry lookup for the latest version. |
| `update` | No | Override or supply the update command. |
| `check` | No | Command run after a successful update. Exit `0` means pass. |
| `hold` | No | Nonempty reason that prevents `update`. |
| `notes` | No | Context printed by `update`. |

### Supported kinds

| Kind | Installed version | Latest version | Default update |
|---|---|---|---|
| `npm` | `npm ls -g --json --depth=0` | `npm view <package> version` | `npm install -g <package>@latest` |
| `bun` | `bun pm ls -g` | `npm view <package> version` | `bun add -g <package>@latest` |
| `uv` | `uv tool list` | PyPI JSON | `uv tool upgrade <package>` |
| `cargo` | `cargo install --list` | crates.io JSON | None; supply `update` |
| `github-release` | Supply `installed` | `gh api` latest release | None; supply `update` |
| `git` | Short local `HEAD` | Short remote `HEAD` | `git pull --ff-only` |
| `custom` | Supply `installed` | Supply `latest`, or leave unknown | Supply `update`, or leave unavailable |

For `git`, `path` must point to a checkout with an `origin` remote. The path is passed to `git` in single quotes, so `~` and shell variables are not expanded: write the full path. A scoped package entry such as `@example/cli` also covers installed `@example/cli-*` packages during discovery.

### One entry per kind

These seven entries load and print their update command with `toolbook update <name> --dry-run`. Replace the names, paths and update commands with your own.

```toml
# npm: the package comes from `npm ls -g`, the latest from `npm view`.
[[tool]]
name = "npm"
kind = "npm"
package = "npm"
repo = "npm/cli"

# bun: the package comes from `bun pm ls -g`, the latest from `npm view`.
[[tool]]
name = "typescript"
kind = "bun"
package = "typescript"
repo = "microsoft/TypeScript"

# uv: a tool installed with `uv tool install`, the latest from PyPI.
[[tool]]
name = "ruff"
kind = "uv"
package = "ruff"
repo = "astral-sh/ruff"

# cargo: a binary from `cargo install`, the latest from crates.io. Cargo has no default update.
[[tool]]
name = "ripgrep"
kind = "cargo"
package = "ripgrep"
repo = "BurntSushi/ripgrep"
update = "cargo install ripgrep --locked"
check = "rg --version >/dev/null"

# github-release: the latest tag comes from `gh api`. You supply how to read the installed version.
[[tool]]
name = "gh"
kind = "github-release"
repo = "cli/cli"
installed = "gh --version | head -1 | cut -d' ' -f3"
update = "brew upgrade gh"
check = "gh --version >/dev/null"

# git: compares the short local HEAD with the short HEAD of `origin`. repo is "" here.
[[tool]]
name = "dotfiles"
kind = "git"
repo = ""
path = "/home/you/src/dotfiles"

# custom: you supply every command. The sed strips the "jq-" prefix so both sides read 1.7.1.
[[tool]]
name = "jq"
kind = "custom"
repo = "jqlang/jq"
installed = "jq --version | cut -d- -f2"
latest = "gh api repos/jqlang/jq/releases/latest --jq .tag_name | sed 's/^jq-//'"
update = "brew upgrade jq"
check = "jq --version >/dev/null"
notes = "Installed with Homebrew."
```

### Hold a tool

A nonempty `hold` stops `update` and shows its text in the status table. The lookups still run.

```toml
[[tool]]
name = "npm"
kind = "npm"
package = "npm"
repo = "npm/cli"
hold = "pinned until the Node 24 upgrade lands"
```

```text
$ toolbook update npm
npm is held: pinned until the Node 24 upgrade lands
```

The command exits with code `3`.

## Interactive mode

`toolbook tui` opens the status table and fills it in as each lookup finishes. It needs an interactive terminal on both standard input and standard output.

| Key | Action |
|---|---|
| `j`, `↓` | Move down |
| `k`, `↑` | Move up |
| `g`, `Home` | Jump to the top |
| `G`, `End` | Jump to the bottom |
| `Enter` | Open or close the detail pane |
| `o` | Show only outdated tools, or all tools again |
| `u` | Ask `Update <name>? y/n`. `y` runs the update and streams its output into a log pane. `n` or `Esc` cancels. |
| `r` | Refresh every row |
| `q` | Quit |
| `Esc` | Cancel a prompt, close the detail pane, or quit when neither is open |
| `Ctrl+C` | Quit at once, even during an update or a prompt |

The detail pane shows the commands toolbook will use for the installed version, the latest version and the update, plus `check`, `notes`, `hold` and the reason a lookup failed. A held tool refuses `u` and shows its reason. While an update runs, `q` and `Esc` wait for it. After the update, toolbook looks the tool up again.

## Configuration

Set `TOOLBOOK_MANIFEST` to use a manifest outside the current directory:

```sh
export TOOLBOOK_MANIFEST="$HOME/.config/toolbook/tools.toml"
```

Without it, toolbook reads `tools.toml` from the current working directory. `TOOLBOOK_INSTALL_DIR` controls only the install script destination.

Successful and failed updates append JSON lines to `updates.jsonl` beside the manifest. Each record has a UTC timestamp, the tool name, the versions before and after, and the check result. This file is local state and Git ignores it.

## Security

- The manifest is trusted configuration. Its commands run through `sh -c` and can execute arbitrary code.
- Default commands use fixed package manager, registry, GitHub and Git operations.
- Registry and GitHub output is untrusted. Version strings are trimmed, one leading `v` is removed, and only ASCII letters, digits, `.`, `+`, `_` and `-` are accepted, up to 64 characters.
- A malformed version becomes `unknown`. Fetched version text is never inserted into a shell command.
- `update` runs the entry's `update` field, or the kind's default when the field is empty, and then its `check`. Both go through `sh -c`. Nothing else runs.
- A held tool cannot run its update command. `update` prints the hold reason and exits with code `3`.
- Lookups time out after 20 seconds. Discovery listings time out after 60 seconds. Updates time out after 30 minutes and checks after 10 minutes.
- `install.sh` copies only a locally built binary and uses no elevated privileges.

Review any manifest before you run `status`, `discover` or `update`, especially one supplied by another person.

## Troubleshooting and FAQ

> [!TIP]
> When a version looks wrong, run the tool's `installed` command and its `latest` command in your shell and compare the two outputs. The [wrong version form](https://github.com/0xCydral/toolbook/issues/new?template=wrong-version.yml) asks for both.

<details>
<summary><b>A tool shows <code>unknown</code>.</b></summary>

One of its two lookups failed, or returned something that is not a version. The reason is in the last column of the coloured table, in the `reason` field of `--json` and as `problem` in the `tui` detail pane. The plain piped table has no reason column, so use `--json` there.

| Reason | What it means |
|---|---|
| `no installed command`, `no latest command` | A `custom` tool is missing `installed` or `latest`. |
| `timeout` | A lookup ran longer than 20 seconds. |
| `command failed: <message>` or `command failed (exit N)` | The command exited with an error. The message is the first non-empty line of its stderr, or of its stdout when stderr is empty, cut to 120 characters. With no output at all, you get the exit code. |
| `bad version string` | The reply failed the version rules: it is empty after trimming, longer than 64 characters, does not start with a letter or digit, or holds other characters. |
| `not installed` | The package is not in the package manager's global listing. |
| `bad registry reply`, `no version in registry reply`, `bad npm ls reply` | The registry or the listing returned something toolbook cannot read. |
| `empty reply` | The lookup printed nothing, or `null`. |

</details>

<details>
<summary><b>A tool shows <code>outdated</code> but I am on the latest version.</b></summary>

toolbook compares the two cleaned strings and calls any difference `outdated`. It has no version ordering. The usual cause is two commands that print the same version in different shapes, for example `jq-1.7.1` against `1.7.1`. One leading `v` is removed for you, and nothing else is. Set `installed` or `latest` so both print the same shape, as the `jq` entry above does. A `git` tool compares a 12 character commit hash, so it is outdated whenever the local `HEAD` differs from the remote `HEAD`, including when you are ahead of it.

</details>

<details>
<summary><b>A tool shows <code>unknown</code> with <code>command failed</code> for a GitHub release.</b></summary>

The `github-release` kind and any `gh api` command in your manifest use the GitHub CLI. `gh` uses its own login and its own rate limit. toolbook reads no token variable. Run `gh auth status`, sign in with `gh auth login`, and try again. An unauthenticated or rate limited `gh` makes the lookup fail, and the `reason` carries the first line `gh` printed.

</details>

<details>
<summary><b>The output is plain text, or has no colour.</b></summary>

The coloured table appears only when standard output is a terminal. Piped or redirected output keeps the plain table, and `--json` is always plain. A non-empty `NO_COLOR` turns colour off in `status`. The progress line on stderr appears only when stderr is a terminal. The `tui` draws through crossterm, which also skips colour codes when `NO_COLOR` is non-empty. toolbook has no code of its own for that.

</details>

<details>
<summary><b><code>toolbook tui</code> says <code>needs an interactive terminal</code>.</b></summary>

`tui` needs a terminal on standard input and standard output, and exits with code 2 without one. Use `toolbook status` in scripts and pipes.

</details>

<details>
<summary><b><code>update</code> says a tool has no update command.</b></summary>

`cargo`, `github-release` and `custom` tools have no default update command. Add an `update` field. `toolbook update NAME --dry-run` shows the command toolbook would run, and exits with code 1 when there is none.

</details>

<details>
<summary><b>What does <code>discover</code> find?</b></summary>

It lists global packages that no manifest entry covers. It reads `npm ls -g --json --depth=0`, `bun pm ls -g`, `uv tool list` and `cargo install --list`, and prints one `kind package version` line per package, sorted. A scoped entry such as `@example/cli` also covers `@example/cli-*`. It does not look at `github-release`, `git` or `custom` tools. A manager that is missing or fails is skipped with a line on stderr.

</details>

<details>
<summary><b>What leaves my machine?</b></summary>

toolbook sends nothing itself. The commands it runs contact the hosts listed under [Legal](#legal). It writes only `updates.jsonl` beside the manifest, and only after an update.

</details>

## Contributing

The most useful help is a report where a version looks wrong. Use the [wrong version form](https://github.com/0xCydral/toolbook/issues/new?template=wrong-version.yml) for that and the [bug report form](https://github.com/0xCydral/toolbook/issues/new?template=bug-report.yml) for crashes and errors.

For code changes, read [CONTRIBUTING.md](CONTRIBUTING.md). In short: keep a pull request to one change, add a test, run the four CI commands, and use Conventional Commits.

## Legal

toolbook runs only the commands written in your manifest, plus the default commands for the kinds you pick. It sends no data of its own and has no network code. The commands it runs contact these hosts:

| Command | Host |
|---|---|
| `npm view`, `npm install` | The npm registry that your `npm` is configured for. |
| `bun add` | The registry that your `bun` is configured for. |
| `uv tool upgrade` | The package index that your `uv` is configured for. |
| `curl` for `uv` tools | `pypi.org` |
| `curl` for `cargo` tools | `crates.io` |
| `gh api` | The GitHub host that your `gh` is signed in to. |
| `git ls-remote`, `git pull` | The `origin` remote of each `git` checkout in your manifest. |
| Anything in `installed`, `latest`, `update` or `check` | Whatever you wrote there. |

The demo tracks cargo, gh, jq, npm, rg and uv. toolbook is not affiliated with those projects.

toolbook is licensed under the MIT license. See [LICENSE](LICENSE).

---

## For developers

Everything below is reference material: settings, the repository layout, the tests, the demo build and the known limits. Users do not need it.

### Settings

toolbook has no configuration file beyond the manifest. Three environment variables and a few flags control a run.

| Setting | Default | Effect |
|---|---|---|
| `TOOLBOOK_MANIFEST` | `tools.toml` in the current directory | Path of the manifest. An empty value counts as unset. |
| `TOOLBOOK_INSTALL_DIR` | `$HOME/.local/bin` | Destination of `install.sh`. It must be an absolute path. |
| `NO_COLOR` | Unset | A non-empty value turns off colour in `status`. |
| `status --json` | Off | Print one JSON array instead of a table. |
| `status --outdated` | Off | Print only outdated tools. The summary line still counts every tool. |
| `update --dry-run` | Off | Print the update command and run nothing. |

| Timeout | Value |
|---|---:|
| A version lookup | 20 seconds |
| A `discover` listing | 60 seconds |
| An update command | 30 minutes |
| A check command | 10 minutes |

### Repository layout

| Path | What it holds |
|---|---|
| `src/main.rs` | Argument parsing, exit codes and the choice of command. |
| `src/manifest.rs` | The manifest types and their validation. |
| `src/kinds.rs` | The default commands for each kind and the parsers for each package manager's listing. |
| `src/status.rs` | The parallel lookups, the comparison, the JSON output and the plain table. |
| `src/versions.rs` | The version string rules that all fetched text passes through. |
| `src/procmgr.rs` | Runs one shell command with a timeout and captures both streams. |
| `src/pretty.rs` | The coloured table, the progress line and the summary line. |
| `src/tui.rs` | The ratatui interface: rows, detail pane, update prompt and log pane. |
| `src/update.rs` | The update, its check and the `updates.jsonl` record. |
| `src/discover.rs` | Global packages that the manifest does not cover. |
| `src/timefmt.rs` | UTC ISO 8601 timestamps without a date crate. |
| `tests/cli.rs`, `tests/fixtures/` | CLI tests that run the built binary, and the package manager output they parse. |
| `tools.toml`, `install.sh` | The example manifest and the install script. |
| `docs/` | The banners, the demo recording and its tape, and the how-it-works diagram. |
| `.github/` | The CI workflow, the issue forms and the pull request template. |

### Tests

```sh
cargo fmt --check
cargo clippy -- -D warnings
cargo test
cargo build --release
```

[CI](.github/workflows/ci.yml) runs those four commands on GitHub-hosted Ubuntu runners. `cargo test` runs unit tests for parsers, validation, version filtering, timestamps and package coverage. Integration tests exercise the CLI: held-tool refusal, hostile version output, the JSON shape, update records, `--dry-run`, plain piped output and the `tui` terminal check. Tests use temporary manifests and fixtures. They do not contact package registries. The project has no unsafe Rust.

### Rebuilding the demo

The demo needs [vhs](https://github.com/charmbracelet/vhs). From the repository root:

```sh
cargo build --release
vhs docs/demo.tape
```

The tape reads its manifest from `/tmp/toolbook-demo/tools.toml`. That manifest tracks cargo, gh, jq, npm, rg and uv, gives each one an `installed` command (npm uses the default) and holds uv. The recording answers `n` at the update prompt, so nothing on the machine changes. `vhs` writes `docs/assets/demo.gif` and the reduced-motion poster `docs/assets/demo-poster.png`.

### Known limits

- This is alpha software. Manifest fields and output may change.
- Any unequal valid version is reported as `outdated`. toolbook does not implement semantic-version ordering.
- Git tools compare commit hashes, not release versions.
- `github-release` tools need an explicit `installed` command and usually an explicit `update` command.
- Cargo, GitHub release and custom tools have no default update command.
- `uv` tracks tools installed by `uv tool`, not every Python package in a virtual environment.
- Discovery depends on package manager output formats and may skip a manager that is missing or fails.
- Package managers and Git remotes must already be installed and configured.
- Windows is not supported by the shell command runner or the install script.
- `cargo` tracks Cargo-installed binaries, not the Rust toolchain itself. Remove that entry from the example `tools.toml` if it does not match your installation.

### Credits and licenses

toolbook is MIT licensed. See [LICENSE](LICENSE). It builds on [ratatui](https://github.com/ratatui/ratatui) and [crossterm](https://github.com/crossterm-rs/crossterm) for the interactive view, [serde](https://github.com/serde-rs/serde) and [serde_json](https://github.com/serde-rs/json) for JSON, and [toml](https://github.com/toml-rs/toml) for the manifest. `Cargo.lock` pins their versions.
