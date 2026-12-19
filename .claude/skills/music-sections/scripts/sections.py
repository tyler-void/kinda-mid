"""Split a song into sections from kinda-mid's own analysis and describe each one, including how
the oscilloscope behaves there; optionally line a screen recording of kinda-mid up with the song
and pull stills per section, so the music and the visual can be read side by side.

    python sections.py DIR [--recording REC.mp4] [--crop W:H:X:Y]

DIR holds analysis.json / analysis.f32 (examples/analyze.rs) and beats.json
(tools/beat-export/fullsong.py), and song.txt (the song's path, for --recording). Writes, in DIR:
sections.json, sections.md, timeline.svg/.png, and with --recording, recording.png.
Needs numpy; rsvg-convert, ffmpeg and magick for the pictures.
"""

import argparse
import base64
import html
import json
import pathlib
import subprocess
import sys

import numpy as np

BAND = ["bass", "mid", "treble"]
# The scope's "carrier": trace content at or below this many cycles across the trace. With the
# default 50 ms segment, 8 cycles is 160 Hz: kick, 808 and bass.
CARRIER_CYCLES = 8
MIN_SECTION_S = 8.0
KERNEL_S = 8.0  # half-width of the novelty kernel


def load(dir_):
    h = json.loads((dir_ / "analysis.json").read_text())
    rec = np.fromfile(dir_ / "analysis.f32", np.float32).reshape(-1, h["record_len"])
    field = lambda name: rec[:, h["layout"][name]["offset"] : h["layout"][name]["offset"] + h["layout"][name]["len"]]
    beats = json.loads((dir_ / "beats.json").read_text()) if (dir_ / "beats.json").exists() else {"beats": [], "downbeats": []}
    return h, field, beats


def frame_features(h, field):
    fps = h["fps"]
    lv = field("level_db").astype(float)
    onset_env = field("onset")[:, 0].astype(float)
    formants = field("formants").astype(float)
    width = field("width").astype(float)
    # The drawn spectrum's shape at 16 log-spaced points across the plot (timbre).
    pts_len = field("points_len")[:, 0].astype(int)
    pts = field("points")
    xs = np.linspace(0.05, 0.95, 16)
    shape = np.zeros((len(lv), 16))
    for i in range(len(lv)):
        n = pts_len[i]
        if n >= 2:
            p = pts[i, : 2 * n].reshape(n, 2)
            shape[i] = np.interp(xs, p[:, 0], p[:, 1])
    # The scope as drawn: how much it changes frame to frame (relative to its size), how busy it
    # is (zero crossings), and how much of it is the slow carrier.
    s = field("scope").astype(float)
    size = np.mean(np.abs(s), axis=1)
    jitter = np.full(len(s), np.nan)
    jitter[1:] = np.mean(np.abs(s[1:] - s[:-1]), axis=1) / np.maximum(size[1:], 1e-4)
    jitter[size < 1e-3] = np.nan  # silence: no trace to follow
    centred = s - s.mean(axis=1, keepdims=True)
    crossings = np.count_nonzero(np.diff(np.signbit(centred), axis=1), axis=1).astype(float)
    spectrum = np.abs(np.fft.rfft(centred, axis=1)) ** 2
    carrier = spectrum[:, 1 : CARRIER_CYCLES + 1].sum(1) / np.maximum(spectrum[:, 1:].sum(1), 1e-12)
    carrier[size < 1e-3] = np.nan
    return dict(fps=fps, lv=lv, onset_env=onset_env, formants=formants, width=width, shape=shape,
                jitter=jitter, crossings=crossings, carrier=carrier, size=size)


def windows(n_frames, fps, beats):
    """Bar windows from the downbeats when they look like bars (1-5 s); else 2 s windows."""
    dur = n_frames / fps
    db = np.array([t for t in beats.get("downbeats", []) if 0 < t < dur])
    if len(db) > 8 and 1.0 <= np.median(np.diff(db)) <= 5.0:
        edges = np.concatenate([[0.0], db, [dur]])
        kind = "bars (Live Zero downbeats)"
    else:
        edges = np.arange(0.0, dur, 2.0)
        edges = np.append(edges, dur)
        kind = "2 s windows (no usable downbeats)"
    edges = edges[np.concatenate([[True], np.diff(edges) > 0.05])]
    return edges, kind


def window_table(f, edges, onsets):
    fps = f["fps"]
    rows = []
    for a, b in zip(edges[:-1], edges[1:]):
        i, j = int(a * fps), max(int(a * fps) + 1, int(b * fps))
        sl = slice(i, j)
        nan_mean = lambda x: float(np.nanmean(x)) if np.any(~np.isnan(x)) else float("nan")
        rows.append(dict(
            start=a, end=b,
            lv=f["lv"][sl].mean(0),
            density=sum(1 for t in onsets if a <= t < b) / (b - a),
            shape=f["shape"][sl].mean(0),
            formants=f["formants"][sl].mean(0),
            width=f["width"][sl].mean(0),
            jitter=nan_mean(f["jitter"][sl]),
            crossings=float(np.mean(f["crossings"][sl])),
            carrier=nan_mean(f["carrier"][sl]),
        ))
    return rows


def vectors(rows):
    """Standardised per-window features for the self-similarity (levels, density, timbre, voice)."""
    m = np.array([np.concatenate([r["lv"], [r["density"]], 0.5 * r["shape"] / 4, r["formants"]]) for r in rows])
    m = (m - m.mean(0)) / np.maximum(m.std(0), 1e-6)
    return m


def novelty(m, half):
    """Foote's checkerboard novelty over the cosine self-similarity."""
    unit = m / np.maximum(np.linalg.norm(m, axis=1, keepdims=True), 1e-9)
    ssm = unit @ unit.T
    k = np.arange(-half, half)
    g = np.exp(-((k + 0.5) / (0.5 * half)) ** 2)
    side = np.sign(k + 0.5)  # -1 before the centre, +1 after
    kernel = np.outer(g, g) * np.outer(side, side)  # + within the past and within the future, - across
    n = len(m)
    nov = np.zeros(n)
    padded = np.pad(ssm, half, mode="edge")
    for i in range(n):
        nov[i] = np.sum(padded[i : i + 2 * half, i : i + 2 * half] * kernel)
    nov = np.maximum(nov, 0)
    return nov / max(nov.max(), 1e-9), ssm


def boundaries(nov, edges, min_windows):
    n = len(nov)
    thresh = nov.mean() + 0.3 * nov.std()
    cands = [i for i in range(1, n) if nov[i] >= thresh and nov[i] == nov[max(0, i - min_windows) : i + min_windows + 1].max()]
    picked = []
    for i in sorted(cands, key=lambda i: -nov[i]):
        if all(abs(i - j) >= min_windows for j in picked) and i >= min_windows // 2 and n - i >= min_windows // 2:
            picked.append(i)
    return sorted(picked)


def describe(rows, cuts, m, edges, f, beats):
    idx = [0, *cuts, len(rows)]
    loud_all = np.array([r["lv"].max() for r in rows])
    sections, means = [], []
    for a, b in zip(idx[:-1], idx[1:]):
        rs = rows[a:b]
        w = np.array([r["end"] - r["start"] for r in rs])
        avg = lambda key: np.average(np.array([r[key] for r in rs], dtype=float), axis=0, weights=w)
        nanavg = lambda key: (lambda v, ww: float(np.average(v[~np.isnan(v)], weights=ww[~np.isnan(v)])) if np.any(~np.isnan(v)) else float("nan"))(np.array([r[key] for r in rs], float), w)
        start, end = rs[0]["start"], rs[-1]["end"]
        bt = np.array([t for t in beats.get("beats", []) if start <= t < end])
        bpm = 60.0 / np.median(np.diff(bt)) if len(bt) > 3 else float("nan")
        lv = avg("lv")
        sec = dict(start=round(start, 2), end=round(end, 2), bpm=round(bpm, 1) if bpm == bpm else None,
                   level_db=[round(x, 1) for x in lv], onsets_per_s=round(float(avg("density")), 2),
                   width=[round(x, 2) for x in avg("width")], f1_f2=[round(x, 2) for x in avg("formants")],
                   scope_change=round(nanavg("jitter"), 3), scope_crossings=round(float(avg("crossings")), 1),
                   scope_carrier=round(nanavg("carrier"), 2))
        sections.append(sec)
        means.append(m[a:b].mean(0))
    # Letters: a section like an earlier one (cosine > 0.8 on the standardised features) shares its letter.
    letters, protos = [], []  # protos[k]: the first section given letter chr(65 + k)
    for v in means:
        sims = [float(v @ p / (np.linalg.norm(v) * np.linalg.norm(p) + 1e-9)) for p in protos]
        if sims and max(sims) > 0.8:
            letters.append(chr(65 + int(np.argmax(sims))))
        else:
            protos.append(v)
            letters.append(chr(64 + len(protos)))
    # Plain-words tags, relative to this song.
    lo, hi = np.percentile(loud_all, 25), np.percentile(loud_all, 75)
    dens = np.array([s["onsets_per_s"] for s in sections])
    for s, letter in zip(sections, letters):
        tags = []
        top = max(s["level_db"])
        tags.append("quiet" if top < lo else "loud" if top > hi else "medium")
        b, mid, tr = s["level_db"]
        if b > mid + 3:
            tags.append("bass-led")
        elif mid > b + 3:
            tags.append("mids-led")
        if s["onsets_per_s"] < 0.6 * np.median(dens):
            tags.append("sparse")
        elif s["onsets_per_s"] > 1.3 * np.median(dens):
            tags.append("busy")
        if s["scope_carrier"] == s["scope_carrier"] and s["scope_carrier"] > 0.6:
            tags.append("scope: slow carrier")
        s["label"] = letter
        s["tags"] = tags
    return sections


def spectrogram(song, width, height):
    """A Spek-style picture of the whole song (ffmpeg showspectrumpic: log frequency, 20 Hz-20 kHz,
    mono), as a PNG data URI for the timeline. None if ffmpeg cannot read the song."""
    try:
        png = subprocess.run(["ffmpeg", "-v", "error", "-i", song, "-vn", "-ac", "1", "-lavfi",
                              f"showspectrumpic=s={width}x{height}:legend=0:fscale=log:start=20:stop=20000:color=magma:drange=90",
                              "-f", "image2pipe", "-vcodec", "png", "-"], capture_output=True, check=True).stdout
    except subprocess.CalledProcessError:
        return None
    return "data:image/png;base64," + base64.b64encode(png).decode()


def svg_timeline(path, f, rows, edges, nov, sections, beats, title, song=None):
    W, left, right = 1800, 140, 30
    dur = edges[-1]
    X = lambda t: left + (W - left - right) * t / dur
    tracks = [("spectrogram", 200), ("levels dB", 150), ("onsets/s", 70), ("scope change", 70), ("scope carrier", 70), ("novelty", 70)]
    H = 70 + sum(h + 18 for _, h in tracks) + 40
    pal = ["#f5c2e7", "#94e2d5", "#fab387", "#b4befe", "#f9e2af", "#a6e3a1", "#89dceb", "#eba0ac"]
    out = [f'<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{H}" font-family="sans-serif" font-size="14">',
           f'<rect width="{W}" height="{H}" fill="#11111b"/>',
           f'<text x="{left}" y="28" fill="#cdd6f4" font-size="18">{html.escape(title)}</text>']
    letters = sorted({s["label"] for s in sections})
    color = {l: pal[k % len(pal)] for k, l in enumerate(letters)}
    top0 = 50
    for s in sections:
        out.append(f'<rect x="{X(s["start"]):.1f}" y="{top0}" width="{X(s["end"]) - X(s["start"]):.1f}" height="{H - top0 - 40}" fill="{color[s["label"]]}" opacity="0.08"/>')
        out.append(f'<line x1="{X(s["start"]):.1f}" y1="{top0}" x2="{X(s["start"]):.1f}" y2="{H - 40}" stroke="#6c7086" stroke-width="1"/>')
        out.append(f'<text x="{X(s["start"]) + 4:.1f}" y="{top0 + 14}" fill="{color[s["label"]]}" font-weight="bold">{s["label"]}</text>')
    y = top0 + 22
    mids = [(r["start"] + r["end"]) / 2 for r in rows]
    for name, h in tracks:
        out.append(f'<text x="10" y="{y + h / 2:.0f}" fill="#a6adc8">{name}</text>')
        out.append(f'<rect x="{left}" y="{y}" width="{W - left - right}" height="{h}" fill="none" stroke="#313244"/>')
        def line(vals, lo, hi, col, width=1.6):
            pts = [f"{X(t):.1f},{y + h - h * (min(max(v, lo), hi) - lo) / (hi - lo):.1f}" for t, v in zip(mids, vals) if v == v]
            if pts:
                out.append(f'<polyline points="{" ".join(pts)}" fill="none" stroke="{col}" stroke-width="{width}"/>')
        if name == "spectrogram":
            uri = spectrogram(song, W - left - right, h) if song else None
            if uri:
                out.append(f'<image x="{left}" y="{y}" width="{W - left - right}" height="{h}" preserveAspectRatio="none" href="{uri}"/>')
            # Heights measured with test tones (showspectrumpic's log scale is not exactly log10).
            for frac, label in ((0.2025, "100"), (0.565, "1k"), (0.9025, "10k")):
                yy = y + h - h * frac
                out.append(f'<text x="{left - 8}" y="{yy + 4:.0f}" fill="#6c7086" font-size="11" text-anchor="end">{label}</text>')
        elif name == "levels dB":
            for b, col in enumerate(["#fab387", "#f5c2e7", "#94e2d5"]):
                line([r["lv"][b] for r in rows], -60, 0, col)
        elif name == "onsets/s":
            line([r["density"] for r in rows], 0, max(1, max(r["density"] for r in rows)), "#cba6f7")
        elif name == "scope change":
            j = [r["jitter"] for r in rows]
            line(j, 0, max(0.5, np.nanpercentile(j, 98)), "#f38ba8")
        elif name == "scope carrier":
            line([r["carrier"] for r in rows], 0, 1, "#f9e2af")
        else:
            line(list(nov), 0, 1, "#b4befe")
        y += h + 18
    for t in beats.get("downbeats", []):
        out.append(f'<line x1="{X(t):.1f}" y1="{H - 40}" x2="{X(t):.1f}" y2="{H - 32}" stroke="#585b70"/>')
    for t in np.arange(0, dur, 15):
        out.append(f'<text x="{X(t):.1f}" y="{H - 14}" fill="#a6adc8" text-anchor="middle">{int(t // 60)}:{int(t % 60):02d}</text>')
    out.append("</svg>")
    path.write_text("\n".join(out))
    subprocess.run(["rsvg-convert", str(path), "-o", str(path.with_suffix(".png"))], check=True)


def align(recording, song, rate=8000):
    """Song time at the recording's t=0, by cross-correlating their audio (either may start first)."""
    pcm = lambda p: np.frombuffer(subprocess.run(["ffmpeg", "-v", "error", "-i", str(p), "-vn", "-ac", "1", "-ar", str(rate),
                                                  "-f", "f32le", "-"], capture_output=True, check=True).stdout, np.float32)
    a, b = pcm(recording), pcm(song)
    n = 1 << int(np.ceil(np.log2(len(a) + len(b))))
    c = np.fft.irfft(np.fft.rfft(b, n) * np.conj(np.fft.rfft(a, n)), n)
    lag = int(np.argmax(c))
    if lag > n // 2:
        lag -= n  # the recording started before the song
    seg = b[max(0, lag) : max(0, lag) + len(a)]
    aa = a[max(0, -lag) : max(0, -lag) + len(seg)]
    peak = float(np.dot(aa, seg) / (np.sqrt(np.dot(aa, aa) * np.dot(seg, seg)) + 1e-12))
    return lag / rate, peak


def recording_sheet(dir_, recording, song, sections, crop, per_section=4):
    at, peak = align(recording, song)
    dur = float(subprocess.run(["ffprobe", "-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0", str(recording)],
                               capture_output=True, text=True, check=True).stdout)
    tmp = dir_ / "recording-frames"
    tmp.mkdir(exist_ok=True)
    tiles = []
    for s in sections:
        a, b = max(s["start"], at), min(s["end"], at + dur)
        if b - a < 1.0:
            continue
        for k in range(per_section):
            t_song = a + (b - a) * (k + 0.5) / per_section
            out = tmp / f"{s['label']}-{t_song:07.2f}.png"
            vf = (f"crop={crop}," if crop else "") + "scale=480:-2"
            subprocess.run(["ffmpeg", "-v", "error", "-y", "-ss", f"{t_song - at:.3f}", "-i", str(recording), "-frames:v", "1",
                            "-vf", vf, str(out)], check=True)
            tiles += ["-label", f"{s['label']} {int(t_song // 60)}:{t_song % 60:05.2f}", str(out)]
    if not tiles:
        return None, at, peak
    sheet = dir_ / "recording.png"
    subprocess.run(["magick", "montage", *tiles, "-tile", f"{per_section}x", "-geometry", "+6+6", "-background", "#11111b",
                    "-fill", "#cdd6f4", "-pointsize", "16", str(sheet)], check=True)
    return sheet, at, peak


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("dir")
    ap.add_argument("--recording")
    ap.add_argument("--crop", help="ffmpeg crop W:H:X:Y of the meter in the recording")
    args = ap.parse_args()
    dir_ = pathlib.Path(args.dir)
    h, field, beats = load(dir_)
    f = frame_features(h, field)
    onsets = [o[0] for o in h["onsets"]]
    edges, kind = windows(len(f["lv"]), f["fps"], beats)
    rows = window_table(f, edges, onsets)
    m = vectors(rows)
    win = float(np.median(np.diff(edges)))
    half = max(2, int(round(KERNEL_S / win)))
    nov, _ = novelty(m, half)
    cuts = boundaries(nov, edges, max(2, int(round(MIN_SECTION_S / win))))
    sections = describe(rows, cuts, m, edges, f, beats)
    song = (dir_ / "song.txt").read_text().strip() if (dir_ / "song.txt").exists() else dir_.name
    title = pathlib.Path(song).stem[:90]
    summary = dict(song=song, duration=round(edges[-1], 2), windows=kind, sections=sections,
                   scope=dict(change="mean |trace_t - trace_(t-1)| / mean |trace_t|, per 60 fps frame: 0 = still. NOT a readability measure: Ego Death (which reads well to the owner) scores higher than rap tracks",
                              crossings="zero crossings of the drawn trace (1024 points): busyness",
                              carrier=f"share of the trace's energy at <= {CARRIER_CYCLES} cycles across it (the slow swell under the detail)"),
                   whole_song=dict(scope_change_median=round(float(np.nanmedian(f["jitter"])), 3),
                                   scope_carrier_median=round(float(np.nanmedian(f["carrier"])), 2),
                                   onsets_per_s=round(float(len(onsets) / edges[-1]), 2),
                                   bpm=round(60 / float(np.median(np.diff(beats["beats"]))), 1) if len(beats.get("beats", [])) > 3 else None))
    if args.recording:
        sheet, at, peak = recording_sheet(dir_, pathlib.Path(args.recording), song, sections, args.crop)
        summary["recording"] = dict(path=args.recording, song_time_at_start=round(at, 3), correlation=round(peak, 3),
                                    sheet=str(sheet) if sheet else None)
    (dir_ / "sections.json").write_text(json.dumps(summary, indent=1))
    lines = [f"# {title}", "", f"{summary['duration']:.0f} s, {kind}; whole song: {summary['whole_song']}", "",
             "| | from | to | BPM | bass / mid / treble dB | onsets/s | width b/m/t | scope change | crossings | carrier | tags |",
             "|---|---|---|---|---|---|---|---|---|---|---|"]
    fmt = lambda t: f"{int(t // 60)}:{t % 60:04.1f}"
    for s in sections:
        lines.append(f"| {s['label']} | {fmt(s['start'])} | {fmt(s['end'])} | {s['bpm'] or ''} | {' / '.join(map(str, s['level_db']))} | "
                     f"{s['onsets_per_s']} | {' / '.join(map(str, s['width']))} | {s['scope_change']} | {s['scope_crossings']} | "
                     f"{s['scope_carrier']} | {', '.join(s['tags'])} |")
    if "recording" in summary:
        r = summary["recording"]
        lines += ["", f"Recording: song time {r['song_time_at_start']} s at its start (correlation {r['correlation']}); stills: {r['sheet']}"]
    (dir_ / "sections.md").write_text("\n".join(lines) + "\n")
    svg_timeline(dir_ / "timeline.svg", f, rows, edges, nov, sections, beats, title, song if pathlib.Path(song).exists() else None)
    print("\n".join(lines))


if __name__ == "__main__":
    sys.exit(main())
