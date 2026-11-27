# toolbook

<p align="center"><picture>
  <source media="(prefers-color-scheme: dark) and (max-width: 600px)" srcset="docs/assets/banner-mobile-dark.svg">
  <source media="(max-width: 600px)" srcset="docs/assets/banner-mobile.svg">
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/banner-dark.svg">
  <img src="docs/assets/banner.svg" alt="toolbook banner with a version board comparing installed and upstream release states" width="1600" style="width:100%;max-width:1600px;height:auto">
</picture></p>

Track installed command-line tools and compare their versions with upstream releases.

<p align="center"><a href="docs/assets/demo.gif"><picture>
  <source media="(prefers-reduced-motion: reduce)" srcset="docs/assets/demo-poster.png">
  <img src="docs/assets/demo.gif" alt="Animated recording of real toolbook status output captured on 2026-11-25: a board of cargo, gh, git, npm and uv with their installed and upstream versions, then a filter to the two outdated rows, npm and uv" width="1040">
</picture></a></p>

The animation replays real output recorded on 2026-11-25 from `target/release/toolbook status` and `target/release/toolbook status --outdated`. Live results can change. The GIF is rendered from the recorded transcript in `scripts/demo_transcript.json` with `python3 scripts/render_demo.py`; it runs no toolbook code.

**Outcome:** npm and uv were outdated among five checked tools. [Open the full-size demo](docs/assets/demo.gif). [Read the text equivalent](#text-equivalent). [See known limits](#known-limits).

<details>
  <summary>Text equivalent</summary>

```text
$ target/release/toolbook status
name   kind            installed  latest   repo             state
cargo  cargo           -          0.101.0  rust-lang/cargo  unknown
gh     github-release  2.105.0    2.105.0  cli/cli          current
git    git             -          -        git/git          unknown
npm    npm             11.19.1    12.2.3   npm/cli          outdated
uv     github-release  0.13.9     0.13.10  astral-sh/uv     outdated

$ target/release/toolbook status --outdated
name  kind            installed  latest   repo          state
npm   npm             11.19.1    12.2.3   npm/cli       outdated
uv    github-release  0.13.9     0.13.10  astral-sh/uv  outdated
```

</details>

**Status: alpha.** The manifest format and command output may change.

## Features

- Compare installed and latest versions from one manifest.
- Report tools as `current`, `outdated`, `held`, or `unknown`.
- Discover global npm, Bun, uv, and Cargo packages missing from the manifest.
- Update one named tool, run its optional check, and record the result.
- Reject malformed version replies before they are compared or printed.

## Requirements

- Rust 1.85 or newer to build from source. Edition 2024 is enabled.
- A Unix-like system with `sh` for manifest commands and the install script.
- Each package manager or tool you want to track.
- Network access for registry and GitHub release lookups.

`cargo` tracks Cargo-installed binaries, not the Rust toolchain itself. Remove that example entry if it does not match your installation.

## Install

Build and install into `~/.local/bin`:

```sh
cargo build --release
./install.sh
```

Ensure `~/.local/bin` is on your `PATH`.

To choose another install directory:

```sh
TOOLBOOK_INSTALL_DIR="$HOME/bin" ./install.sh
```

The script copies an existing release binary. It does not download or run remote installers.

## Quick start

The repository includes a generic `tools.toml` example. Edit its `path` value and remove tools you do not use. Run commands from the repository root, or set `TOOLBOOK_MANIFEST` to your manifest path.

```sh
# Compare every configured tool with its latest upstream version.
toolbook status

# Show only outdated tools.
toolbook status --outdated

# Produce machine-readable output.
toolbook status --json

# List global packages that have no manifest entry.
toolbook discover

# Update one tool, then run its optional check.
toolbook update npm
```

`status` exits successfully when lookups fail. Failed lookups appear as `unknown`. `update` exits `0` on success, `1` on an update or check failure, `2` on invalid input, and `3` when the tool is held.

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

Example:

```toml
[[tool]]
name = "ripgrep"
kind = "github-release"
repo = "BurntSushi/ripgrep"
installed = "rg --version | head -1 | cut -d' ' -f2"
check = "rg --version >/dev/null"
```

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

For `git`, `path` must point to a checkout with an `origin` remote. A scoped package entry such as `@example/cli` also covers installed `@example/cli-*` packages during discovery.

## Configuration

Set `TOOLBOOK_MANIFEST` to use a manifest outside the current directory:

```sh
export TOOLBOOK_MANIFEST="$HOME/.config/toolbook/tools.toml"
```

Without it, toolbook reads `tools.toml` from the current working directory. `TOOLBOOK_INSTALL_DIR` controls only the install script destination.

Successful and failed updates append JSON lines to `updates.jsonl` beside the manifest. Each record contains a UTC timestamp, tool name, before and after versions, and check result. This file is local state and is ignored by Git.

## Security

- The manifest is trusted configuration. Its commands run through `sh -c` and can execute arbitrary code.
- Default commands use fixed package manager, registry, GitHub, and Git operations.
- Registry and GitHub output is untrusted. Version strings are trimmed, one leading `v` is removed, and only ASCII letters, digits, `.`, `+`, `_`, and `-` are accepted, up to 64 characters.
- A malformed version becomes `unknown`. Fetched version text is never inserted into a shell command.
- A held tool cannot run its update command.
- Lookups time out after 20 seconds. Discovery listings time out after 60 seconds. Updates time out after 30 minutes and checks after 10 minutes.
- `install.sh` copies only a locally built binary and uses no elevated privileges.

Review any manifest before running `status`, `discover`, or `update`, especially commands supplied by another person.

## Development

```sh
cargo fmt --check
cargo clippy -- -D warnings
cargo test
cargo build --release
```

The project has no unsafe Rust and uses no external services beyond the package registries, GitHub CLI, and Git remotes named in the manifest.

## Tests

`cargo test` runs unit tests for parsers, validation, version filtering, timestamps, and package coverage. Integration tests exercise the CLI, held-tool refusal, hostile version output, JSON shape, and update records. Tests use temporary manifests and fixtures; they do not contact package registries.

CI runs formatting, Clippy with warnings denied, tests, and a release build on GitHub-hosted Ubuntu runners.

## Known limits

- This is an alpha release. Manifest fields and output may change.
- Any unequal valid version is reported as `outdated`; toolbook does not implement semantic-version ordering.
- Git tools compare commit hashes, not release versions.
- `github-release` tools need an explicit `installed` command and usually an explicit `update` command.
- Cargo, GitHub release, and custom tools have no default update command.
- `uv` tracks tools installed by `uv tool`, not every Python package in a virtual environment.
- Discovery depends on package manager output formats and may skip a manager that is missing or fails.
- Package managers and Git remotes must already be installed and configured.
- Windows is not supported by the shell command runner or install script.

## License

MIT. See [LICENSE](LICENSE).
