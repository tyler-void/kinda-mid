---
id: "01MA74BFZ87DTGX1HKFZNAEFHZ"
kind: "decision"
summary: "judge a visual against the music section by section: the music-sections skill, from the app's own DSP"
provenance:
  origin: "contemporaneous"
  date: "2026-12-19"
paths:
  - ".claude/skills/music-sections/"
rejected:
  - "judging a visual on fixed excerpts (the desk-mode D and Q): the owner rejected that round; a song changes from section to section, and the visual has to be judged where it changes"
  - "Spek for the spectrogram: a GUI with no command-line export; ffmpeg showspectrumpic draws the same picture headless (its log scale measured with test tones: 100 Hz, 1 kHz, 10 kHz at 0.20, 0.565, 0.90 of the height)"
---

Owner's request, 2026-12-19: "make a skill to analyze the music, so you can see each section of the music that correspond to the visual", measured on the owner's own music from start to end. scripts/run.sh: the app's analysis with a copy of ~/.config/kinda-mid (never the live folder), Live Zero beats over the whole song (tools/beat-export/fullsong.py, GPU or --cpu), then scripts/sections.py: bar windows from the downbeats, Foote novelty over standardised levels, onset density, spectrum shape and formants, boundaries at least 8 s apart, letters shared by sections with cosine > 0.8. Per section: band levels (absolute dBFS), onsets/s, BPM, stereo width, and the drawn scope's frame-to-frame change, busyness and carrier share. The change is not a readability measure: Ego Death, which the owner reads easily, scores higher than the rap tracks, and so do the two refinements tried (change after the best sideways shift; change following onsets). Readability has no measure until the owner marks moments where the scope is hard to follow. With --recording it aligns the recording's audio to the song (either may start first) and pulls four stills per section. Output stays in media-src/sections/ (git-ignored): the owner's music is commercial.
