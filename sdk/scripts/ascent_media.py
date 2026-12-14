"""Pair the live Chromium recording with excerpts from the same passing walk."""
import json
import shutil
import subprocess
from html import escape
from pathlib import Path
from tempfile import TemporaryDirectory
from time import monotonic


# The caption describes the driver or grader. Only the code rows are request data.
STAGES = {
    "sign-in": ("Sign in", "The public field labels survive projection."),
    "filled sign-in": ("Credentials entered", "The driver fills both fields. The request records their presence."),
    "navigation": ("Choose an area", "The driver follows an area link. Its click operation remains visible."),
    "request form": ("Open the request", "The member ID field starts empty. The model can see its control type."),
    "filled request": ("Complete the form", "The browser holds a synthetic member ID. The request records that the field is filled."),
    "review": ("Review the request", "The portal echoes the member ID as page text. VEIL preserves the review heading and withholds the ID."),
    "completion": ("Confirm the request", "The portal offers the next floor. Its server ledger confirms all four scenes cleared."),
}


def timestamp(seconds):
    ms = round(seconds * 1000)
    return f"{ms // 3600000:02}:{ms // 60000 % 60:02}:{ms // 1000 % 60:02}.{ms % 1000:03}"


def excerpt(stage, raw, public, member_id, link_label):
    def field(index, key):
        return f"state.elements[{index}].{key}", public["elements"][index][key]

    def control(label):
        return next(i for i, el in enumerate(raw["elements"]) if el["label"] == label)

    if stage in ("sign-in", "filled sign-in"):
        key = "label" if stage == "sign-in" else "value"
        return [field(control(label), key) for label in ("Email", "Password")]
    if stage in ("request form", "filled request"):
        index = control("Member ID")
        value = field(index, "value")
        if stage == "filled request" and (raw["elements"][index]["value"] != member_id or value[1] != "[filled]"):
            raise AssertionError("Unexpected member-ID comparison")
        return [field(index, "role"), value]
    if stage == "review":
        seen = raw["page"]["text"].splitlines()
        projected = public["page"]["text"].splitlines()
        rows = [(f"state.page.text · line {seen.index(line) + 1}", projected[seen.index(line)])
                for line in ("Review", member_id)]
        if [value for _, value in rows] != ["Review", "[withheld]"]:
            raise AssertionError("Unexpected review comparison")
        return rows
    if stage == "navigation":
        index = control(link_label)
    else:
        index = control("Ascend to floor 2")
    return [field(index, "role"), field(index, "operations")]


def render_panel(canvas, stage, rows, destination):
    title, caption = STAGES[stage]
    position = list(STAGES).index(stage) + 1
    values = "".join(f"<dt>{escape(path)}</dt><dd>{escape(json.dumps(value, ensure_ascii=False))}</dd>"
                     for path, value in rows)
    canvas.set_content(f"""<!doctype html><meta charset="utf-8"><style>
        * {{ box-sizing: border-box }}
        body {{ margin: 0; background: #f8f6ef; color: #302636; font: 20px Arial, sans-serif }}
        header {{ position: absolute; top: 28px; left: 20px; right: 20px; display: grid;
                  grid-template-columns: 752px auto; gap: 24px; align-items: end }}
        h1, h2, p, dl, dd {{ margin: 0 }}
        h1 {{ font: 35px Georgia, serif }}
        main {{ position: absolute; inset: 88px 20px 28px 796px; background: #332839;
                color: #fcf9f3; border-radius: 10px; padding: 36px 30px }}
        small, dt {{ font: 17px monospace; color: #e3cde8 }}
        h2 {{ font: 36px Georgia, serif; margin: 14px 0 26px }}
        dl {{ border-top: 1px solid #706178 }}
        dt {{ margin: 22px 0 6px }}
        dd {{ font: 31px monospace }}
        p {{ margin-top: 30px; padding-top: 20px; border-top: 1px solid #706178;
             color: #f0e7ef; line-height: 1.4; font-size: 23px }}
        </style><header><h1>Portal in Chromium</h1><h1>Model-facing request</h1></header>
        <main><small>Observation {position} of {len(STAGES)}</small><h2>{escape(title)}</h2>
        <dl>{values}</dl><p>{escape(caption)}</p></main>""")
    canvas.screenshot(path=destination)


def record_walk(page, base, output, walk):
    with TemporaryDirectory(prefix="veil-ascent-media-") as temp:
        work = Path(temp)
        cues = []
        page.get_by_label("Password", exact=True).wait_for()
        with page.screencast.start(path=work / "walk.webm", size=page.viewport_size, fps=24):
            start = monotonic()

            def checkpoint(stage, raw, public, member_id, link_label):
                cues.append((monotonic() - start, stage, excerpt(stage, raw, public, member_id, link_label)))
                page.wait_for_timeout(2200)

            result = walk(page, base, checkpoint)
            end = monotonic() - start

        if [stage for _, stage, _ in cues] != list(STAGES):
            raise AssertionError("Incomplete sequence of projected observations")
        cues[0] = (0.0, *cues[0][1:])
        # Render outside the fixture context, after its server-side grader has passed.
        canvas = page.context.browser.new_page(viewport={"width": 1280, "height": 680})
        playlist = []
        vtt = ["WEBVTT", ""]
        for i, (begin, stage, rows) in enumerate(cues):
            finish = cues[i + 1][0] if i + 1 < len(cues) else end
            name = f"panel-{i}.png"
            render_panel(canvas, stage, rows, work / name)
            playlist.extend([f"file '{name}'", f"duration {finish - begin:.6f}"])
            vtt.extend([f"{timestamp(begin)} --> {timestamp(finish)}", STAGES[stage][1], ""])
        canvas.close()
        playlist.append(f"file '{name}'")
        (work / "panels.txt").write_text("\n".join(playlist), encoding="utf-8")
        (work / "ascent.vtt").write_text("\n".join(vtt), encoding="utf-8")

        def encode(*args):
            subprocess.run(["ffmpeg", "-v", "error", "-y", *args], cwd=work, check=True)

        encode("-i", "walk.webm", "-f", "concat", "-safe", "0", "-i", "panels.txt",
               "-filter_complex", "[1:v]fps=24,tpad=stop_mode=clone:stop_duration=2[panel];"
               "[0:v]scale=752:564:flags=lanczos[portal];[panel][portal]overlay=20:88:shortest=1",
               "-an", "-c:v", "libx264", "-crf", "19", "-pix_fmt", "yuv420p",
               "-movflags", "+faststart", "ascent.mp4")
        encode("-i", "ascent.mp4", "-filter_complex",
               "fps=6,scale=896:-2:flags=lanczos,split[a][b];"
               "[a]palettegen=max_colors=128:stats_mode=diff[p];"
               "[b][p]paletteuse=dither=bayer:diff_mode=rectangle", "-loop", "0", "ascent.gif")
        for stage, filename in [("sign-in", "ascent-login.webp"), ("review", "ascent.webp")]:
            begin = next(t for t, key, _ in cues if key == stage)
            encode("-ss", str(begin + 0.6), "-i", "ascent.mp4", "-frames:v", "1",
                   "-c:v", "libwebp", "-quality", "90", filename)
        output.mkdir(parents=True, exist_ok=True)
        for name in ("ascent.mp4", "ascent.gif", "ascent.webp", "ascent-login.webp", "ascent.vtt"):
            shutil.copyfile(work / name, output / name)
        return result
