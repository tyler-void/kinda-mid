---
name: music-sections
description: Split a song into its sections (intro, verse, drop, breakdown...) from kinda-mid's own DSP, describe each one in numbers (level per band, onset density, tempo, stereo width, and how the oscilloscope behaves there), and line a screen recording of kinda-mid up with the song so each section's visual can be seen next to its music. Use it in this repo whenever a visual has to be judged against the music it shows ("why does the scope jitter in the chorus", "look at my recording", "does this work on rap / orchestra", "which part of the song is that"), before proposing a change to a visual, and to pick test excerpts by what happens in them rather than by timestamp.
---

# music-sections

kinda-mid's question is whether what the ear hears becomes something the eye can follow. That
changes from section to section of a song: a bare guitar intro, a drop with an 808 under a
vocal, a breakdown. This skill finds the sections and puts numbers and stills on each one, so a
judgement about a visual is about a part of the music, not "the song".

## Run it

```sh
.claude/skills/music-sections/scripts/run.sh SONG                      # sections only
.claude/skills/music-sections/scripts/run.sh SONG --recording REC.mp4  # plus stills per section
.claude/skills/music-sections/scripts/run.sh SONG --recording REC.mp4 --crop 1720:1440:1720:0
```

- SONG: any file ffmpeg reads. The owner's tracks are in `~/Audio`; their screen recordings in
  `~/Videos/Recordings` (3440x1440; kinda-mid is usually the right half, so `--crop
  1720:1440:1720:0`; look at a frame first, it is not always there).
- It analyses with a copy of `~/.config/kinda-mid` (or `SETTINGS=DIR`), so the numbers are those of
  the visual the owner actually runs. Never point SETTINGS at the live config folder.
- Output goes to `media-src/sections/<song name>/` (git-ignored). Never commit it: the owner's
  music is commercial.
- Cost: the analysis runs at ~30x real time. The beats need Live Zero over the whole song: ~3 min
  for 4 minutes of music with `GPU_PYTHON` (onnxruntime-gpu, see run.sh), ~20 min on the CPU.
  An existing `beats.json` in the output folder is reused.

`sections.py DIR` alone re-reads an existing output folder (fast); use it to try `--recording`
on several takes of the same song.

## Read the output

`sections.md` has one row per section; `timeline.png` draws the same over time (band levels,
onset density, scope jitter, scope carrier, novelty, section letters). Open both.

- **Letters**: sections whose features match (cosine > 0.8) share a letter, so A ... A ... means
  the same kind of passage came back. They are found by novelty on bar-synchronous features
  (Live Zero downbeats), so boundaries fall on bars. They are a first cut: say so when you quote
  them, and check a boundary against the audio or the recording before building on it.
- **level dB** (bass < 200 Hz, mid, treble > 4 kHz): absolute band RMS, not the display's
  self-normalised voices. Compare sections within a song, not across songs (mastering differs).
- **onsets/s**: everything that starts (log spectral flux), not only drums.
- **scope change**: mean frame-to-frame change of the drawn trace relative to its size. It is NOT
  a measure of how readable the scope is, and must not be quoted as one: Ego Death, whose scope the
  owner reads easily, scores higher (median 1.05) than Life Is Good or Flower In A Hurricane (0.8);
  so do two refinements tried on 2026-12-19 (change after the best sideways shift, and how much
  of the change follows onsets). Readability has no measure yet. To build one, get timestamps from
  the owner where the scope is hard to follow and where it reads well, and compare those moments.
- **scope crossings**: how busy the trace is (zero crossings across 1024 points).
- **scope carrier**: share of the trace in its slowest cycles (the 808 or bass swell under the
  detail). A high carrier with detail riding on it is how the scope shows a beat and a voice in one
  line (the owner's "Am I Dreaming" recording); a low carrier and high jitter is the hard case.
- **tags** are relative to the song (quiet/loud, bass-led/mids-led, sparse/busy).

## With a recording

`--recording` cross-correlates the recording's audio with the song (either may start first),
reports the song time at the recording's start and the correlation (above ~0.5 is a sure match;
below, check the stills), and writes `recording.png`: four stills per section the recording
covers, labelled with the section letter and song time. Look at it next to `sections.md`: that is
the point of the skill. A screen recording's audio is the desktop mix: another app playing at the
same time lowers the correlation.

## Don't

- Don't treat a section label as musical truth ("chorus"). Describe what the numbers say.
- Don't compare scope jitter between settings without saying which settings each ran with.
- Don't publish, attach or commit anything from `media-src/`.
