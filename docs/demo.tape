# Recorded live against real tools; nothing here is scripted output.
#
#   cargo build --release
#   mkdir -p /tmp/toolbook-demo   # then save the manifest below as /tmp/toolbook-demo/tools.toml
#   vhs docs/demo.tape            (run from the repository root)
#
# The manifest tracks cargo, gh, jq, npm, rg and uv, each with its own `installed`
# command (or the npm default), and `hold`s uv. The recording answers `n` at the
# update prompt, so nothing on the machine is changed.

Output docs/assets/demo.gif

Set Shell bash
Set Theme "Catppuccin Mocha"
Set FontSize 14
Set Width 1100
Set Height 480
Set Padding 20
Set Framerate 30
Set TypingSpeed 50ms

# Setup, hidden: release binary on PATH, work inside the demo folder, bare prompt.
Hide
Type `export PATH="$PWD/target/release:$PATH" TOOLBOOK_MANIFEST=/tmp/toolbook-demo/tools.toml && cd /tmp/toolbook-demo && PS1='$ ' && clear`
Enter
Sleep 500ms
Show

# 1. The coloured table; live progress shows on stderr while the lookups run.
Type "toolbook status"
Sleep 400ms
Enter
Wait+Screen@20s /6 tools/
Sleep 2500ms

# 2. The interactive view: rows fill in as each tool resolves.
Type "clear"
Enter
Type "toolbook tui"
Sleep 400ms
Enter
Wait+Screen@20s /6 tools ·/
Sleep 1500ms

# Move to jq and open its detail pane. This is the poster frame.
Down
Sleep 700ms
Down
Sleep 700ms
Enter
Sleep 1800ms
Screenshot docs/assets/demo-poster.png
Sleep 1500ms

# Outdated only, then ask to update npm and decline.
Type "o"
Sleep 1500ms
Down
Sleep 900ms
Type "u"
Sleep 2200ms
Type "n"
Sleep 1500ms

# A held tool refuses with its reason.
Type "o"
Sleep 700ms
Type "G"
Sleep 700ms
Type "u"
Sleep 2000ms

Type "q"
Sleep 1000ms
