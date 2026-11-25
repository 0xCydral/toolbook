#!/usr/bin/env python3
"""Capture and render the offline toolbook status demo.

After building the release binary, rebuild the real transcript and GIF with:
    python3 scripts/render_demo.py --capture

Regenerate only the GIF from the recorded transcript with:
    python3 scripts/render_demo.py

Requires Pillow and the DejaVu Sans Mono font for deterministic output.
"""

import argparse
from functools import lru_cache
import getpass
from io import BytesIO
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile

from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parent.parent
TRANSCRIPT = ROOT / "scripts" / "demo_transcript.json"
GIF = ROOT / "docs" / "assets" / "demo.gif"
BINARY = ROOT / "target" / "release" / "toolbook"
BUILD_COMMAND = "CARGO_NET_OFFLINE=true nice -n 19 cargo build --release"
CAPTURE_COMMAND = "python3 scripts/render_demo.py --capture"
FINAL_HOLD_MS = 2500
WIDTH, HEIGHT = 860, 460
BAR, PAD, LINE_HEIGHT, FONT_SIZE = 38, 24, 27, 19
BG, CHROME, TEXT, MUTED = (13, 17, 23), (22, 27, 34), (201, 209, 217), (139, 148, 158)
PROMPT, BRIGHT = (63, 185, 80), (240, 246, 252)
STATE_COLORS = {
    "current": (63, 185, 80),
    "outdated": (210, 153, 34),
    "held": (88, 166, 255),
    "unknown": MUTED,
}

DEMO_MANIFEST = """[[tool]]
name = "alpha"
kind = "custom"
repo = ""
installed = "printf '1.4.0\\n'"
latest = "printf '1.4.0\\n'"

[[tool]]
name = "beta"
kind = "custom"
repo = ""
installed = "printf '1.2.0\\n'"
latest = "printf '1.4.0\\n'"

[[tool]]
name = "delta"
kind = "custom"
repo = ""
installed = "printf 'release candidate\\n'"
latest = "printf '2.0.0\\n'"

[[tool]]
name = "gamma"
kind = "custom"
repo = ""
installed = "printf '0.8.0\\n'"
latest = "printf '0.8.0\\n'"
hold = "wait for compatibility check"
"""

COMMANDS = [
    (
        "TOOLBOOK_MANIFEST=tools.toml ./toolbook status",
        "Report the state of every tool in the temporary custom-command manifest.",
    ),
    (
        "TOOLBOOK_MANIFEST=tools.toml ./toolbook status --outdated",
        "Filter the same status table to outdated tools only.",
    ),
]


def load_transcript():
    return json.loads(TRANSCRIPT.read_text(encoding="utf-8"))


def output_states(stdout):
    return [line.split()[-1] for line in stdout.splitlines()[1:] if line.strip()]


def sanitize(text, temp_dir):
    for private, replacement in (
        (str(temp_dir), "$DEMO_DIR"),
        (str(ROOT), "<repo>"),
        (str(Path.home()), "~"),
        (getpass.getuser(), "<account>"),
    ):
        if private:
            text = text.replace(private, replacement)
    return text


def validate_transcript(data):
    if data["manifest"] != DEMO_MANIFEST:
        raise ValueError("transcript manifest does not match the safe offline fixture")
    if [item["command"] for item in data["commands"]] != [item[0] for item in COMMANDS]:
        raise ValueError("transcript commands do not match the demo workflow")
    if [item["exit_code"] for item in data["commands"]] != [0, 0]:
        raise ValueError("both status commands must exit successfully")
    states = [output_states(item["stdout"]) for item in data["commands"]]
    if set(states[0]) != {"current", "outdated", "held", "unknown"}:
        raise ValueError("first output must show all four states")
    if states[1] != ["outdated"] or "beta" not in data["commands"][1]["stdout"]:
        raise ValueError("filtered output must contain only the outdated beta tool")
    if data["final_hold_ms"] != FINAL_HOLD_MS:
        raise ValueError("final result must hold for 2.5 seconds")
    public = json.dumps(data, ensure_ascii=False)
    if re.search(r"/home/|/Users/|[A-Za-z]:\\Users\\|ghp_|github_pat_", public):
        raise ValueError("transcript contains a private path or token")


def capture():
    if not BINARY.is_file():
        raise SystemExit(f"Build first: {BUILD_COMMAND}")
    with tempfile.TemporaryDirectory(prefix="toolbook-demo-") as temp:
        temp_dir = Path(temp)
        shutil.copy2(BINARY, temp_dir / "toolbook")
        (temp_dir / "tools.toml").write_text(DEMO_MANIFEST, encoding="utf-8")
        env = dict(os.environ, TOOLBOOK_MANIFEST="tools.toml")
        records = []
        for command, action in COMMANDS:
            result = subprocess.run(
                ["./toolbook", *command.split()[2:]],
                cwd=temp_dir,
                env=env,
                text=True,
                capture_output=True,
                timeout=30,
                check=False,
            )
            records.append(
                {
                    "command": command,
                    "action": action,
                    "exit_code": result.returncode,
                    "stdout": sanitize(result.stdout, temp_dir),
                    "stderr": sanitize(result.stderr, temp_dir),
                }
            )
    data = {
        "title": "toolbook status with an offline custom-command manifest",
        "action": (
            "Copy the locally built release binary and a temporary four-tool manifest "
            "into a temporary directory, then run status and status --outdated; every "
            "installed and latest command is a local printf, with no package manager, "
            "registry, Git remote, network request, or real user manifest."
        ),
        "build_command": BUILD_COMMAND,
        "capture_command": CAPTURE_COMMAND,
        "network_used": False,
        "sanitization": (
            "Temporary, repository, home, and account strings are replaced if present; "
            "the controlled fixture output contains none of them."
        ),
        "manifest": DEMO_MANIFEST,
        "commands": records,
        "final_hold_ms": FINAL_HOLD_MS,
    }
    validate_transcript(data)
    TRANSCRIPT.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")
    print(f"captured: {TRANSCRIPT.relative_to(ROOT)}")
    return data


@lru_cache(maxsize=2)
def font(bold=False):
    return ImageFont.truetype("DejaVuSansMono-Bold.ttf" if bold else "DejaVuSansMono.ttf", FONT_SIZE)


def build_timeline(data):
    frames = [([], 450, False)]
    lines = []
    for index, record in enumerate(data["commands"]):
        command = "$ " + record["command"]
        lines.append("")
        for end in [*range(2, len(command), 2), len(command)]:
            lines[-1] = command[:end]
            frames.append((lines.copy(), 70, True))
        frames.append((lines.copy(), 180, True))
        for output in record["stdout"].splitlines():
            lines.append(output)
            frames.append((lines.copy(), 110, False))
        if index + 1 < len(data["commands"]):
            lines.append("")
            frames.append((lines.copy(), 250, False))
    frames[-1] = (frames[-1][0], data["final_hold_ms"], False)
    return frames


def draw_line(draw, line, y, cursor=False):
    face = font()
    x = PAD
    if line.startswith("$ "):
        draw.text((x, y), "$ ", font=face, fill=PROMPT)
        x += face.getlength("$ ")
        draw.text((x, y), line[2:], font=font(bold=True), fill=BRIGHT)
        x += font(bold=True).getlength(line[2:])
    else:
        state = line.split()[-1] if line.split() else ""
        if state in STATE_COLORS:
            prefix = line[: -len(state)]
            draw.text((x, y), prefix, font=face, fill=MUTED if line.startswith("name ") else TEXT)
            x += face.getlength(prefix)
            draw.text((x, y), state, font=font(bold=True), fill=STATE_COLORS[state])
            x += font(bold=True).getlength(state)
        else:
            draw.text((x, y), line, font=face, fill=MUTED if line.startswith("name ") else TEXT)
            x += face.getlength(line)
    if x > WIDTH - PAD:
        raise ValueError(f"demo line is too wide: {line}")
    if cursor:
        draw.rectangle((x + 2, y + 2, x + 13, y + FONT_SIZE + 2), fill=TEXT)


def render_frame(lines, cursor=False):
    image = Image.new("RGB", (WIDTH, HEIGHT), BG)
    draw = ImageDraw.Draw(image)
    draw.rectangle((0, 0, WIDTH, BAR), fill=CHROME)
    for index, color in enumerate(((255, 95, 86), (255, 189, 46), (39, 201, 63))):
        x = 16 + index * 20
        draw.ellipse((x, 13, x + 10, 23), fill=color)
    draw.text((WIDTH / 2, BAR / 2), "toolbook status demo", font=font(), fill=MUTED, anchor="mm")
    y = BAR + 18
    for index, line in enumerate(lines):
        draw_line(draw, line, y + index * LINE_HEIGHT, cursor and index + 1 == len(lines))
    draw.text(
        (PAD, HEIGHT - 25),
        "offline fixture / real output / no network",
        font=font(),
        fill=MUTED,
    )
    return image


def render_bytes(data):
    timeline = build_timeline(data)
    frames = [render_frame(lines, cursor) for lines, _, cursor in timeline]
    palette = frames[-1].convert("P", palette=Image.ADAPTIVE, colors=64)
    quantized = [frame.quantize(palette=palette, dither=Image.Dither.NONE) for frame in frames]
    output = BytesIO()
    quantized[0].save(
        output,
        format="GIF",
        save_all=True,
        append_images=quantized[1:],
        duration=[duration for _, duration, _ in timeline],
        loop=0,
        optimize=True,
        disposal=1,
    )
    return output.getvalue()


def render(data):
    payload = render_bytes(data)
    GIF.parent.mkdir(parents=True, exist_ok=True)
    GIF.write_bytes(payload)
    print(f"rendered: {GIF.relative_to(ROOT)} ({len(payload) / 1024:.1f} KiB)")


def check():
    data = load_transcript()
    validate_transcript(data)
    if not GIF.is_file():
        raise SystemExit(f"missing GIF: {GIF.relative_to(ROOT)}")
    if GIF.read_bytes() != render_bytes(data):
        raise SystemExit("GIF does not match the deterministic transcript rendering")
    size = GIF.stat().st_size
    if size >= 2 * 1024 * 1024:
        raise SystemExit(f"GIF is too large: {size} bytes")
    with Image.open(GIF) as image:
        if image.format != "GIF" or not 800 <= image.width <= 1000:
            raise SystemExit("GIF must be 800-1000 pixels wide")
        durations = []
        for index in range(image.n_frames):
            image.seek(index)
            image.load()
            durations.append(image.info.get("duration", 0))
    total = sum(durations)
    if not 5000 <= total <= 15000:
        raise SystemExit(f"GIF duration must be 5-15 seconds, got {total} ms")
    if durations[-1] != FINAL_HOLD_MS:
        raise SystemExit(f"final hold must be {FINAL_HOLD_MS} ms")
    print(
        f"OK: {image.width}x{image.height}, {image.n_frames} frames, {total} ms, "
        f"{size / 1024:.1f} KiB, final hold {durations[-1]} ms"
    )


def selftest():
    data = load_transcript()
    validate_transcript(data)
    assert output_states("name state\nbeta outdated\n") == ["outdated"]
    assert sanitize(str(ROOT) + " " + str(Path.home()), Path("/demo")) == "<repo> ~"
    timeline = build_timeline(data)
    assert timeline[-1][1] == 2500
    assert 5000 <= sum(duration for _, duration, _ in timeline) <= 15000
    final_lines = timeline[-1][0]
    for record in data["commands"]:
        assert "$ " + record["command"] in final_lines
        assert all(line in final_lines for line in record["stdout"].splitlines())
    print("selftest: ok")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--capture", action="store_true", help="rerun the safe workflow")
    mode.add_argument("--check", action="store_true", help="validate and decode the GIF")
    mode.add_argument("--selftest", action="store_true", help="run plain logic assertions")
    args = parser.parse_args()
    if args.capture:
        render(capture())
    elif args.check:
        check()
    elif args.selftest:
        selftest()
    else:
        render(load_transcript())


if __name__ == "__main__":
    main()
