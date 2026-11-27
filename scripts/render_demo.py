#!/usr/bin/env python3
"""Render docs/assets/demo.gif from the recorded real toolbook output.

The GIF visualises scripts/demo_transcript.json. Rendering runs no toolbook
code and uses no network, browser, server, or model.

    python3 scripts/render_demo.py          # rewrite docs/assets/demo.gif
    python3 scripts/render_demo.py --check  # verify the GIF and README

Requires Pillow. Fonts: Liberation Sans and Fira Mono, then DejaVu, then
Pillow's built-in font, so the output is deterministic on one machine.
"""

import argparse
from functools import lru_cache
from io import BytesIO
import json
from pathlib import Path
import re

from PIL import Image, ImageDraw, ImageFont, ImageSequence

ROOT = Path(__file__).resolve().parent.parent
TRANSCRIPT = ROOT / "scripts" / "demo_transcript.json"
GIF = ROOT / "docs" / "assets" / "demo.gif"
POSTER = ROOT / "docs" / "assets" / "demo-poster.png"
README = ROOT / "README.md"

WIDTH, HEIGHT = 1040, 620
MIN_MS, MAX_MS, MIN_FINAL_HOLD_MS, MAX_BYTES = 10_000, 12_000, 2_500, 3_000_000
STEP_MS = 50

# Depager Cobalt: white ground, saturated cobalt.
WHITE, COBALT, INK = (255, 255, 255), (0, 71, 255), (10, 27, 77)
SOFT_BLUE, MUTED, LINE = (206, 220, 255), (104, 114, 140), (226, 232, 250)
AMBER_TINT = (255, 249, 232)
CHIPS = {  # state: (background, text)
    "current": ((219, 245, 228), (13, 120, 58)),
    "outdated": ((255, 234, 190), (140, 80, 0)),
    "unknown": ((231, 233, 240), (84, 92, 114)),
}

BAND_H, HEAD_Y, ROWS_Y, ROW_H = 112, 136, 192, 68
COL_TOOL, COL_INSTALLED, COL_UPSTREAM, COL_STATE = 56, 420, 600, 800
TOOLS_LEFT = ("name", "kind", "installed", "latest", "repo", "state")

FONTS = {
    "sans": ["/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
             "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"],
    "bold": ["/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
             "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf"],
    "mono": ["/usr/share/fonts/opentype/fira/FiraMono-Medium.otf",
             "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf"],
}


@lru_cache(maxsize=None)
def font(kind, size):
    for path in FONTS[kind]:
        if Path(path).exists():
            return ImageFont.truetype(path, size)
    return ImageFont.load_default(size)


def fail(message):
    raise SystemExit(f"FAIL: {message}")


def load_transcript():
    t = json.loads(TRANSCRIPT.read_text(encoding="utf-8"))
    for key in ("schema_version", "captured_at", "command", "exit_code", "stdout", "stderr",
                "network", "provenance", "rebuild_command", "outdated_capture"):
        if key not in t:
            fail(f"transcript lacks {key}")
    for key in ("command", "exit_code", "stdout", "stderr"):
        if key not in t["outdated_capture"]:
            fail(f"transcript outdated_capture lacks {key}")
    if t["exit_code"] != 0 or t["outdated_capture"]["exit_code"] != 0:
        fail("transcript records a non-zero exit code")
    return t


def parse_table(stdout):
    lines = [ln for ln in stdout.splitlines() if ln.strip()]
    header = re.split(r"\s{2,}", lines[0].strip())
    if tuple(header) != TOOLS_LEFT:
        fail(f"unexpected columns {header}")
    rows = []
    for line in lines[1:]:
        cells = re.split(r"\s{2,}", line.strip())
        if len(cells) != len(header):
            fail(f"cannot split row {line!r}")
        row = dict(zip(header, cells))
        if row["state"] not in CHIPS:
            fail(f"no chip colour for state {row['state']!r}")
        rows.append(row)
    return rows


def ease(p):
    p = max(0.0, min(1.0, p))
    return p * p * (3 - 2 * p)


def tracked(draw, xy, text, fnt, fill, spacing=1.6):
    x, y = xy
    for ch in text:
        draw.text((x, y), ch, font=fnt, fill=fill)
        x += draw.textlength(ch, font=fnt) + spacing


def draw_row(base, row, y, alpha, tint):
    layer = Image.new("RGBA", (WIDTH, ROW_H), (0, 0, 0, 0))
    d = ImageDraw.Draw(layer)
    d.rectangle((40, 0, WIDTH - 40, ROW_H - 1),
                fill=tuple(round(w + (a - w) * tint) for w, a in zip(WHITE, AMBER_TINT)) + (255,))
    d.line((40, ROW_H - 1, WIDTH - 40, ROW_H - 1), fill=LINE + (255,), width=1)
    d.text((COL_TOOL, 9), row["name"], font=font("bold", 25), fill=INK)
    d.text((COL_TOOL, 40), row["repo"], font=font("sans", 15), fill=MUTED)
    for x, key in ((COL_INSTALLED, "installed"), (COL_UPSTREAM, "latest")):
        value = row[key]
        d.text((x, 21), value, font=font("mono", 22), fill=INK if value != "-" else MUTED)
    bg, fg = CHIPS[row["state"]]
    d.rounded_rectangle((COL_STATE, 17, COL_STATE + 140, 51), radius=17, fill=bg)
    d.ellipse((COL_STATE + 16, 30, COL_STATE + 24, 38), fill=fg)
    d.text((COL_STATE + 34, 23), row["state"], font=font("bold", 17), fill=fg)
    if alpha < 1:
        layer.putalpha(layer.getchannel("A").point(lambda v: round(v * alpha)))
    base.alpha_composite(layer, dest=(0, y))


def compose(items, command, footer_left, cursor=False):
    img = Image.new("RGBA", (WIDTH, HEIGHT), WHITE + (255,))
    d = ImageDraw.Draw(img)
    d.rectangle((0, 0, WIDTH, BAND_H), fill=COBALT)
    d.text((56, 20), "Version status", font=font("bold", 38), fill=WHITE)
    prompt = "$ " + command
    d.text((56, 70), prompt, font=font("mono", 19), fill=SOFT_BLUE)
    if cursor:
        x = 56 + d.textlength(prompt, font=font("mono", 19)) + 3
        d.rectangle((x, 72, x + 10, 94), fill=WHITE)
    for x, label in ((COL_TOOL, "TOOL"), (COL_INSTALLED, "INSTALLED"),
                     (COL_UPSTREAM, "UPSTREAM"), (COL_STATE, "STATE")):
        tracked(d, (x, HEAD_Y + 15), label, font("bold", 14), COBALT)
    d.rectangle((40, HEAD_Y + 44, WIDTH - 40, HEAD_Y + 45), fill=COBALT)
    for row, y, alpha, tint in items:
        if alpha > 0:
            draw_row(img, row, y, alpha, tint)
    d.text((56, 566), footer_left, font=font("bold", 18), fill=INK)
    return img


def build_frames(t):
    rows = parse_table(t["stdout"])
    kept_rows = parse_table(t["outdated_capture"]["stdout"])
    by_name = {r["name"]: r for r in rows}
    if kept_rows != [by_name.get(r["name"]) for r in kept_rows]:
        fail("--outdated rows differ from the same rows in the full status capture")
    if [r["name"] for r in kept_rows] != [r["name"] for r in rows if r["state"] == "outdated"]:
        fail("--outdated rows are not exactly the outdated rows")

    command = t["command"]
    typed = t["outdated_capture"]["command"]
    if not typed.startswith(command):
        fail("the --outdated command does not extend the status command")
    suffix = typed[len(command):]
    kept = {r["name"] for r in kept_rows}
    ys = [ROWS_Y + i * ROW_H for i in range(len(rows))]
    full_footer = f"{len(rows)} tools  ·  exit {t['exit_code']}"
    kept_footer = f"{len(kept_rows)} outdated  ·  exit {t['outdated_capture']['exit_code']}"

    frames = []

    def add(items, cmd, footer, ms, cursor=False):
        img = compose(items, cmd, footer, cursor)
        d = ImageDraw.Draw(img)
        note = f"Recorded {t['captured_at']}  ·  live results can change"
        w = d.textlength(note, font=font("sans", 17))
        d.text((WIDTH - 56 - w, 568), note, font=font("sans", 17), fill=MUTED)
        frames.append((img.convert("RGB"), ms))

    add([], command, "", 700)
    for i in range(len(rows)):
        done = [(rows[j], ys[j], 1.0, 0.0) for j in range(i)]
        last = i == len(rows) - 1
        for k in range(1, 7):
            p = ease(k / 6)
            items = done + [(rows[i], ys[i] + round(14 * (1 - p)), p, 0.0)]
            ms = (500 + (2200 if last else 0)) if k == 6 else STEP_MS
            add(items, command, full_footer if last and k == 6 else "", ms)
    full = [(r, ys[i], 1.0, 0.0) for i, r in enumerate(rows)]
    for j in range(1, len(suffix) + 1):
        add(full, command + suffix[:j], full_footer, 250 if j == len(suffix) else STEP_MS, cursor=True)
    new_ys = {}
    for r in kept_rows:
        new_ys[r["name"]] = ROWS_Y + len(new_ys) * ROW_H
    steps = 18
    for k in range(1, steps + 1):
        # Remove non-matching rows before moving the kept rows. This prevents
        # npm from crossing the still-visible gh and git rows during the filter.
        fade = ease(min(1.0, k / 6))
        move = ease(max(0.0, (k - 6) / (steps - 6)))
        items = []
        for i, r in enumerate(rows):
            if r["name"] in kept:
                y = round(ys[i] + (new_ys[r["name"]] - ys[i]) * move)
                items.append((r, y, 1.0, move))
            else:
                items.append((r, ys[i], 1 - fade, 0.0))
        add(items, typed, kept_footer if k == steps else full_footer, 3000 if k == steps else STEP_MS)
    return frames


def render_bytes(t):
    frames = build_frames(t)
    paletted = [im.quantize(colors=128, method=Image.Quantize.MEDIANCUT, dither=Image.Dither.NONE)
                for im, _ in frames]
    buf = BytesIO()
    paletted[0].save(buf, format="GIF", save_all=True, append_images=paletted[1:],
                     duration=[ms for _, ms in frames], loop=0, optimize=False)
    return buf.getvalue(), sum(ms for _, ms in frames)


def write_poster():
    with Image.open(GIF) as gif:
        gif.seek(gif.n_frames - 1)
        gif.convert("RGB").save(POSTER, optimize=True)


def check_poster(expected):
    if not POSTER.exists():
        fail("docs/assets/demo-poster.png is missing; run without --check first")
    with Image.open(POSTER) as poster:
        if poster.convert("RGB").tobytes() != expected:
            fail("demo-poster.png differs from the GIF's final frame")


def check_readme(t):
    text = README.read_text(encoding="utf-8")
    if 'src="docs/assets/demo.gif"' not in text or 'href="docs/assets/demo.gif"' not in text:
        fail("README does not link docs/assets/demo.gif")
    if 'srcset="docs/assets/demo-poster.png"' not in text:
        fail("README does not provide the reduced-motion poster")
    if "<details>" not in text or "Text equivalent" not in text:
        fail("README lacks the Text equivalent block")
    for cap in (t, t["outdated_capture"]):
        block = f"$ {cap['command']}\n{cap['stdout']}"
        if block not in text:
            fail(f"README text equivalent lacks the exact output of {cap['command']}")
    if t["captured_at"] not in text or "live results can change" not in text.lower():
        fail("README demo prose lacks the capture date or the live-results caveat")


def check():
    t = load_transcript()
    first, planned_ms = render_bytes(t)
    second, _ = render_bytes(t)
    if first != second:
        fail("two renders in one process differ")
    data = GIF.read_bytes()
    if data != first:
        fail("docs/assets/demo.gif differs from a fresh render of the transcript")
    if len(data) >= MAX_BYTES:
        fail(f"GIF is {len(data)} bytes, over {MAX_BYTES}")
    durations, shots = [], []
    with Image.open(BytesIO(data)) as im:
        if im.size != (WIDTH, HEIGHT):
            fail(f"GIF is {im.size}, expected {(WIDTH, HEIGHT)}")
        if im.info.get("loop") != 0:
            fail("GIF does not loop")
        for frame in ImageSequence.Iterator(im):
            rgb = frame.convert("RGB")
            if rgb.size != (WIDTH, HEIGHT):
                fail("a frame has the wrong size")
            durations.append(frame.info["duration"])
            shots.append(rgb.tobytes())
    total = sum(durations)
    if not MIN_MS <= total <= MAX_MS or total != planned_ms:
        fail(f"duration {total} ms, planned {planned_ms} ms, allowed {MIN_MS}-{MAX_MS}")
    if durations[-1] < MIN_FINAL_HOLD_MS:
        fail(f"final hold is {durations[-1]} ms")
    if shots[0] == shots[-1]:
        fail("first and last frame are identical")
    check_poster(shots[-1])
    check_readme(t)
    print(f"{len(shots)} frames, {WIDTH}x{HEIGHT}, {total} ms, final hold {durations[-1]} ms, "
          f"{len(data)} bytes, byte-identical rebuild")
    print("RESULT pass")


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--check", action="store_true", help="verify the GIF, then exit")
    args = parser.parse_args()
    if args.check:
        check()
        return
    data, total = render_bytes(load_transcript())
    GIF.parent.mkdir(parents=True, exist_ok=True)
    GIF.write_bytes(data)
    write_poster()
    print(f"wrote {GIF.relative_to(ROOT)}: {len(data)} bytes, {total} ms")


if __name__ == "__main__":
    main()
