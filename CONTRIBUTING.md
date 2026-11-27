# Contributing

The most useful contribution is a report where a version looks wrong.

## Report a problem

- A tool shown as `outdated` or `current` when it should not be, or a version that is read wrongly: use the [wrong version form](https://github.com/0xCydral/toolbook/issues/new?template=wrong-version.yml). Include the manifest entry and the tool's own version output.
- A crash, a hang or an error: use the [bug report form](https://github.com/0xCydral/toolbook/issues/new?template=bug-report.yml).

Check the [troubleshooting section](README.md#troubleshooting-and-faq) first. The `unknown` reasons, version strings that differ in shape and plain output when piped are covered there.

## Change the code

1. Keep a pull request to one change.
2. Add or update a test. Unit tests sit beside the code in `src/`, and CLI tests sit in `tests/cli.rs`. Tests use temporary manifests and fixtures and must not contact a registry.
3. Run the same four commands as CI and expect all of them to pass:

   ```sh
   cargo fmt --check
   cargo clippy -- -D warnings
   cargo test
   cargo build --release
   ```

4. Use [Conventional Commits](https://www.conventionalcommits.org/), for example `fix: keep a held tool out of the update path`.

Fetched version text must never reach a shell command. Every version passes through `src/versions.rs` first. Raise an issue before you change that rule.

## Set up

```sh
git clone https://github.com/0xCydral/toolbook
cd toolbook
cargo test
```

The layout of `src/` is described in the [README](README.md#repository-layout).
