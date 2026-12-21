# kinda-mid desk deltas: specs from Tyler's design system

Source: Tyler's "kinda-mid" design system and the "0.1 beside a proposal" prototype (Claude Design, 2026-12-19).
Tyler kept all nine deltas and the hierarchy rule. Each delta is an option, off by default, and 0.1 stays the default look.

## Rules (from the design system)

1. Start from 0.1. Keep its soft lights, its grain, its one bold spectrum line and its living scope trace. Nothing new replaces them.
2. One small step at a time, each shown beside 0.1 on the same song.
3. No visual is demoted or blurred away. Overlap is part of the look. Solve a clash with lightness and a keyline, not with zones.
4. Catppuccin Mocha (0.1 ships "Catppuccin Mocha Pink").
5. It must survive H.264: no single-pixel detail that changes every frame.
6. Abstract, not literal: no icons, symbols, rooms or pins; never a dashboard.
- Keep what 0.1's scope does on kick and clap: big, slow, nearly square waves on every kick, a spiky burst at the end of the trace on a clap.
- Hierarchy, brightest first: the spectrum line, then the scope, then the mouth and the stereometer as texture behind them. It comes from the alphas and the keyline in these specs, never from blurring or removing anything.
- Lengths are in units of the 1720x1440 reference window; scale them by the window's height.
- Numbers marked "measured" come from the prototype or a synthetic test. Re-measure them on real captures.

## Order to build in (one per round)

1. Keyline
2. PannedSparks
3. Layout
4. CalmScope
5. BandScope (an alternative to CalmScope: the two options exclude each other)
6. Afterglow
7. StereoField
8. ChordColours
9. MelodyThread (pitch from the mix for now; the isolated vocal later)
10. Rosensweig (a third value of PannedSparks' `sparks` option; a ferrofluid pool on the open floor)

---

## Keyline

A crust shadow at 55% under the spectrum line and the scope trace keeps them readable where a bright light or busy art sits behind them, without dimming the lights.

**The problem, measured:** the spectrum line is 12.3:1 on the bare ground. Over the centre of a Halo light at full bass it drops to 3.5:1 (peach) or 3.6:1 (pink). The mauve end of the trace drops to 2.6:1. This is the "Halo blobs sometimes cover the curves" problem.

**The delta:** stroke each line's own path first in `keyline` (crust #11111b at 55%), 5 px wide (4.5 px under the trace), with round joins, then the line itself on top. Measured with it: the line is at 7.5:1 and the trace at 5.6:1 over the same lights.

**What it keeps:** the lights at full strength. Dimming them would demote a visual, which is against the rules.

**For Claude Code:** in `src/visuals/spectrum/render.rs` and `oscilloscope/render.rs`, draw the same path twice, the keyline first. Option `keyline: false` by default.

---

## PannedSparks

Treble sparkles where it sits in the stereo field, as soft sparks that live a quarter of a second, and not as 1-px glints re-picked nine times a second.

**The problem:** 0.1's glints are single pixels, and every lit pixel gets a new random draw 9 times a second. Compression turns them to noise, and they take bits from the rest of the frame. In the synthetic test at 3 Mbit/s, they cost the wax and grain 3.5 dB PSNR, against 0.4 dB for soft sparks. At CRF 23 they add 2.08 Mbit/s, against 0.30.

**The delta:**
- **Shape and life:** each spark is a soft disc (σ about 1.3 px) that fades in and out over 0.25 s (sin²) and drifts a little upward with the wax.
- **Count:** about 120 alive at full treble on a 960×800 frame, scaled by area.
- **Placement:** only on lit surfaces (wax body or lights), as in 0.1. Across the width, they are spread around `0.5 + 0.42 × pan`, where pan comes from the treble's left/right balance.

**What it shows:** where the hats and cymbals sit, left or right. 0.1 shows this only in the corner stereometer.

**Instead of the average pick:** not stereo pins and not a bigger goniometer, which would be literal or a zone.

**For Claude Code:** `src/visuals/render/shaders/halo.wgsl`: replace `floor(time * 9.0)` per-pixel glints with a small instanced spark buffer from `halo.rs`. Add per-band treble L/R energy to the backdrop's inputs. Option `sparks: "glints"` by default, `"soft"` new.

---

## Layout

The open floor gives each of the two long lines the whole width: the spectrum line (frequency) across the top and the scope (time) across the bottom. The stereometer rises behind the scope, and the mouth moves under the voice's own frequencies.

**The problem in 0.1:** the bottom 40% is split into three side by side: the scope (1150 px, which stops two-thirds of the way across), the stereometer's half-disc (570 px), and the correlation bar with its +1 / 0 / −1 labels at the right edge. Three instruments in a strip read as a panel. Meanwhile the band between the spectrum line and the scope holds only the faint mouth.

**The placement, and why each part goes there:**
- **Spectrum line:** full width, top 7% to 56% of the height (0.1: 7% to 60%). Its floor rises a little, which gives the band below more room. Where the line sinks below its floor (a quiet low or high end, as on a cello piece), it fades out within 40 px (of 1440), smoothly, and its keyline with it: below the floor is the scope's lane, and a line sinking through it cuts the scope's bass waves. 0.1's stacked layout still lets it sink. Silence counts as sunk: a band at or under the capture floor (unknown, drawn on the floor in 0.1) rests at the fade's full depth, and the last 6 dB above the capture floor lead down to it, so a band easing into silence keeps falling, then fades, instead of lying flat along the floor or flipping between the floor and the fade (quiet passages, and a top octave hovering at a codec's cutoff).
- **Scope:** full width, its lane from 53% to 83% of the height (770–1190 px of 1440), baseline at 68%, the same 8% fade at each end. A loud swing (about half scale, ±105 px) ends just above the stereometer's dome (its top at 77%); only a near-full swing dips into it. (First specced as the bottom 40%, baseline at 80%: the baseline itself sat inside the dome and every downswing ran through it. Then 680–1100, baseline 62%, clear of the dome even at full scale: on screen that left about 120 px of empty space above the dome and read as too high.) Time is a horizontal line, so it gets the whole horizontal; a line that stops two-thirds of the way across reads as a pane.
- **Stereometer:** a half-disc of radius 330 px, centred at the bottom middle, drawn behind the scope. Stereo is about left and right, so it is the one meter that is symmetric about the centre, and a mono signal rises straight up the middle. Its dots are at 42% (0.1: 55%), because it sits behind the scope.
- **Correlation:** the bar and its labels go. The reading becomes the tint of the stereometer's outer arc: `contour-ink` while L and R agree, toward `correlation-out` red only as they cancel, alpha 0.10 + 0.22 × max(0, −correlation), 1.2 px. The number was an engineering readout; the tint keeps the warning without adding an instrument. (First specced as green for in phase: music's correlation is almost always positive, so the arc was green all the time.)
- **Mouth:** centred and 40% wide, over the stereometer's dome. (First specced at 56%, under 300 Hz–3 kHz on the spectrum's own axis; on screen that sat about 100 px right of the dome and read as off centre. What the mouth shows does not depend on where it sits: it always speaks the mids.) Its rows run from 24% to 74% of the height, which puts the lips at about 47%, just under the line. 0.1 has it centred, 66% wide, with rows from 16% to 94%.

**Hierarchy, brightest first:** the spectrum line, then the scope, then the mouth and the stereometer as texture behind them. Depth replaces walls: overlap is resolved by lightness and the keyline.

**For Claude Code:** `src/ui/app` (the stacked layout: the scope at full width, the stereometer drawn under it); `halo.wgsl`'s `MOUTH_TOP`, `MOUTH_BOTTOM` and `MOUTH_WIDTH`, plus a new centre-x, as uniforms; and the stereometer's correlation-meter side gaining an `arc` mode. Put it behind an option, `layout: "stacked"` by default and `"open"` new.

---

## CalmScope

The bold scope line follows only bass and voice, so it stops shaking between hits, and 0.1's full trace stays as a ghost that flashes on every kick and clap.

**The problem:** 0.1's scope shows every band at once in a 50 ms window. Across 1150 px that is about 2 samples a pixel, so any content above about 5 kHz draws zigzags 1 to 2 px apart. The whole trace changes shape on every frame: it moves too fast.

**Keep:** what 0.1's scope does on kick and clap (asset `scope-on-kick-and-clap.jpg`): big, slow, nearly square waves on every kick, and a spiky burst on a clap.

**The delta:**
- **Body line:** the mid signal through a zero-phase low-pass near 1.1 kHz (two one-pole passes, forward and back), drawn 1.7 px at 95%. It follows a rise within 15 ms, so a kick lands at once, and lets go over 90 ms, so the jitter between hits calms.
- **Ghost:** 0.1's own trace, unchanged, at 16% opacity. A hit lifts it to 78%: the energy above 1.1 kHz in the newest 45% of the window, measured against its own recent level, triggers it, and it falls back over 120 ms. A clap or snare flashes exactly as it does in 0.1. Steady hi-hat hiss stays quiet.
- Fill to the baseline under the body line at 13%. The 8% fade at each end is unchanged.

**Compare against 0.1:** in the drop, the hits should read the same; between them, the bold line should move like the bass and voice, not like the hats.

**For Claude Code:** `src/visuals/oscilloscope/render.rs`, which draws a second path from a low-passed copy of the samples, and `processor.rs`, which keeps the previous frame's low-passed samples for the 15 ms / 90 ms hold. Put it behind an option (`calm: false` by default), next to `persistence_time_constant`.

---

## BandScope

The scope runs the full width and splits into bass, mids and treble **side by side**, each part under its own frequencies on the spectrum line above, joined into one continuous line.

**Why side by side, not stacked:** stacking the three bands in one lane was rejected on 2026-12-19 because it tangled them. Laid along the frequency axis, they never cross, and the scope and the spectrum line share one meaning for left to right: low on the left, high on the right.

**The delta:**
- **Split:** zero-phase low-passes at 250 Hz and 4 kHz (0.1's own band edges). Bass is below 250 Hz, the mids are 250 Hz–4 kHz, the treble is above 4 kHz.
- **Where each part sits:** bass from the left edge to x(250 Hz) = 36.6%, the mids to x(4 kHz) = 76.7%, the treble to the right edge. These are the spectrum's own log positions.
- **Each part at its own pace:** windows of 50 ms (bass), 12 ms (mids) and 3 ms (treble). The bass and mids start on a rising zero crossing (searched over 8 ms), so they stand still on a steady note. The treble is drawn as the column-wise peak, a shimmer.
- **Its own gain:** each part scales toward 85% of the amplitude (60% for the treble), between 0.4× and 6×. A band that is quiet against its own last ~8 s stays quiet, so hiss is not blown up. This is the automatic gain on kinda-mid's to-do list, done per band.
- **Joined as one line:** each part tapers to the baseline over 7% at each end, and the parts hold briefly (rise 12 ms, fall 70 ms, 30 ms for the treble).
- **Colour:** `band-bass` peach, `band-mid` pink, `band-treble` mauve, blended across each boundary, with the fill to the baseline at 13%.

**Keep, from 0.1:** the kick still lands as big slow waves (now in the bass part), the clap still bursts (in the mids part), and the hats shimmer on the right.

**The spectrum line can match (added 2026-12-21, at the owner's suggestion):** an off-by-default spectrum option, `band_colours`, colours the line in the same three sections: `band-bass` peach below 250 Hz, `band-mid` pink to 4 kHz, `band-treble` mauve above, with a 14 px (of 1440) blend each side of an edge. The edges are placed on the spectrum's own axis (its scale, range and direction), so they sit over the scope's segments when the spectrum spans 20 Hz–20 kHz on its log axis, as the scope assumes. Only the line changes: its fill, keyline and afterglow keep their colours.

**For Claude Code:** `src/visuals/oscilloscope/bands.rs` already splits the bands (the off-by-default 3-band mode). Change its drawing from stacked lanes to segments along x in `render.rs`. Option `band_layout: "segments"`.

---

## Afterglow

The spectrum line's last few seconds rise into the empty sky above it as soft, grainy light, so a build visibly thickens and a breakdown lets the sky go dark.

**The space it uses:** the top of the window above the line, which 0.1 leaves empty except for the grid and the wax.

**The delta:** every frame, the current line is drawn into an exposure buffer at a third of the view's resolution: pink at 8.5%, 10 px wide, with a 2-px mauve glow. The buffer then moves up 82 px a second (in 1440-px window units). It sways sideways a little (0.3 px at 1.7 Hz) and fades with a 2.6 s time constant. Each frame resamples it, so it diffuses like smoke. It is blended with **screen** at 90%, under the fill and the line. It fades out over the 140 px above the spectrum floor, never on a straight edge.

**What it shows:** what the song has been doing. Held notes and chords leave bright columns. A drop blooms across the bass. Silence clears the sky.

**Instead of the average pick:** not a scrolling spectrogram and not stacked ridgelines (a waterfall). Those are the first thing any generator draws, and the rejected room prototype already had one. This is halation, from Enhalation: the line's own light, kept.

**H.264:** it is soft and low in detail by construction, so it survives.

**For Claude Code:** a new pass in `src/visuals/spectrum/render.rs`, with a ping-pong render target at 1/3 size (draw, shift, fade), composited before the fill. Option `afterglow: false` by default.

---

## StereoField

0.1's dot cloud, kept as small as it is and drawn the same way, with each band in its own colour and a short trail; the half-disc's rim becomes the meter, replacing the correlation bar.

**The dots, as small as 0.1's:**
- Every sample of the newest 20 ms (0.1's `segment_duration`), drawn as 2-px dots, consecutively. This is why 0.1's cloud, chaotic as it is, reads as dots joined into a line; sparse or random sampling loses it.
- Each band's own mid/side samples (split at 250 Hz and 4 kHz), in `band-bass` peach, `band-mid` pink and `band-treble` mauve at 55%, each scaled against its own last ~8 s.
- Mono rises straight up; a panned sound leans toward its side; out of phase lies flat. The bass stays a straight peach line up the centre while the hats fan out in mauve.
- A short trail: the dots fade over about 60 ms in a buffer the size of the half-disc. That is enough to smooth the flicker for H.264 without smudging the dots.

**The rim is the meter:** stroke width 1.0 + 2 × loudness (RMS of the window against its last ~8 s; rise 30 ms, fall 300 ms). Colour: `contour-ink` while L and R agree, and toward `correlation-out` red only as they cancel (correlation below 0). Alpha 0.18 + 0.22 × loudness. It is texture behind the scope, so at most 3 px at 40%. (First specced at up to 8.2 px and 75%, tinting toward `correlation-in-phase` green as L and R agree: music's correlation is almost always positive, so the rim was a thick saturated green nearly all the time, the loudest thing on screen.) The +1 / 0 / −1 bar and its labels go; the only text left is a faint **L** and **R** at the ends of the base.

**Instead of the average pick:** not a needle VU meter or a separate level bar, which would be one more instrument. Loudness and phase are two properties of the same field.

**For Claude Code:** `src/visuals/stereometer/render.rs`: per-band dot colours from a band split in `processor.rs`, a dot-age fade, and the correlation meter as the arc's stroke. Option `field: false` by default.

---

## ChordColours

The lights and wax take the colour of the chord being played, from all 12 Catppuccin Mocha accents set round the circle of fifths. The spectrum line stays pink as the anchor.

**The map** (C at red, one accent per step round the circle of fifths): C `#f38ba8` red · G `#fab387` peach · D `#f9e2af` yellow · A `#a6e3a1` green · E `#94e2d5` teal · B `#89dceb` sky · F♯ `#74c7ec` sapphire · C♯ `#89b4fa` blue · G♯ `#b4befe` lavender · D♯ `#cba6f7` mauve · A♯ `#f5c2e7` pink · F `#eba0ac` maroon. Rosewater and flamingo stay out of the map; they are kept for glints and sparks.

**Why this order:** chords next to each other on the circle of fifths are the closely related ones (I, IV, V). So a song's colours move between neighbouring hues, and at any moment the three lit colours are always analogous: they are combined well by construction. A frequency-to-hue rainbow, the average visualizer pick, would instead show every colour at once, all the time.

**The delta:** the chroma (12 pitch-class energies from 65 Hz to 4.2 kHz) is smoothed over 0.6 s and matched against major and minor triads. A new root wins only by 12%. The five lights become: the root, the next fifth, their mix (the old bridge light), the previous fifth and the fifth after next. Their peak alphas stay as in 0.1. Each colour eases toward its target over 2.5 s.

**What it shows:** harmony, which 0.1 does not show: a key change or a chorus shift recolours the room.

**For Claude Code:** a chroma pass in `src/dsp.rs`, a chord estimate in `halo.rs`, and `LIGHTS` becoming per-frame uniforms. Option `chroma: false` by default.

---

## MelodyThread

The melody's pitch drips off the spectrum line, at the frequency where it was sung, as a thin lavender ink line falling into the space under the line.

**The space it uses:** the band between the spectrum line and the scope, where 0.1 has only the faint mouth.

**The delta:** a bead sits on the spectrum line at the melody's fundamental. Each frame leaves a point at the line's height at that frequency, and the point falls at 74 px a second (1440-px units). The thread is drawn through those points: a smooth curve in `contour-lavender`, 0.9 to 4.3 px wide by loudness, thinning and fading over 3.4 s. A held note drops straight down, vibrato wiggles, a leap swings sideways. When the singing stops, the thread breaks off and falls away.

**What it shows:** the melody, which 0.1 does not show: the pitch monitor Tyler already keeps open, drawn as ink and not as a note grid. Lavender is already the voice's colour in 0.1 (the lips).

**Instead of the average pick:** not a piano roll or note lanes, which would be a dashboard.

**What it needs:** a pitch for the melody. In the synthetic song it is exact. From a mix it is rough: the prototype's "Your track" uses a harmonic sum over 110–900 Hz. A real build should take the pitch from the isolated vocal (the vocal-isolation work), using YIN or pYIN with an octave check.

**For Claude Code:** a pitch tracker in the DSP, plus a new layer in `src/visuals/spectrum/render.rs` that keeps a 3.4 s ring of points. Option `melody_thread: false` by default.

---

## Rosensweig

The treble as a still place of its own: on the open floor, a low pool of dark ferrofluid lies along the window's bottom edge, and past a critical field its surface stands up in a lattice of spikes, as a ferrofluid does under a magnet. The lattice never moves; only the spikes' height and sharpness change, slowly, with the music's sections.

**The idea:** tweeters carry ferrofluid in their voice-coil gap. Here the pool is that fluid and the treble is the magnet. Past a critical field, a ferrofluid surface jumps (hysteretically) from flat to a lattice of spikes: the Rosensweig or normal-field instability.

**Where it moved, and why:** the first version (2026-12-21) grew the spikes on the lava's wax. Tyler's verdict on its captures: fun to look at but tiring to the eyes ("nhìn vui nhưng mệt mắt"). The wax already moves with the bass, so the eye followed two motions on one object. The treble needs a still place of its own, so the spikes moved off the wax into a pool along the bottom edge, and the wax went back to 0.1's rim. Per-hat detail stays in BandScope's mauve shimmer; the pool changes with sections.

**Sources:**
- Cowley, M. D., and Rosensweig, R. E. (1967), "The interfacial stability of a ferromagnetic fluid", *Journal of Fluid Mechanics* 30(4): the instability.
- Gollwitzer, C., Rehberg, I., and Richter, R. (2006), "Via hexagons to squares in ferrofluids: experiments on hysteretic surface transformations under variation of the normal magnetic field", [arXiv:nlin/0607059](https://arxiv.org/abs/nlin/0607059): the hysteretic jump from flat to spikes.
- Gollwitzer, C., Matthies, G., Richter, R., Rehberg, I., and Tobiska, L. (2006), "The surface topography of a magnetic fluid: a quantitative comparison between experiment and numerical simulation", [arXiv:nlin/0604009](https://arxiv.org/abs/nlin/0604009): the spikes' shape. (First cited here as Richter & Barashenkov; their paper is [arXiv:nlin/0504009](https://arxiv.org/abs/nlin/0504009), "Two-dimensional solitons on the surface of magnetic fluids", on single spikes in the hysteretic regime.)

**The delta**, each trait with one job (all numbers starting points, to tune by eye):
- **The pool:** a low dark band along the open floor's bottom edge (3.5% of the height, plus the back row's feet). The stereometer's dome sits in it and parts it: the pool and its spikes taper to nothing over about 50 px (of 1440) beside the dome, and taper out over 5% of the width at the window's left and right edges. Spike tips stay below the scope's lane (under 1190 of 1440): at full field they reach about 1260.
- **A fixed lattice:** two staggered rows, a hex lattice seen at a low angle. The front row's crests stand at whole spacings (3% of the window's height, fixed in pixels, scaled with the window); the back row half a spacing over, 0.3 spacings higher on screen, 60% as tall and darker. Only height and sharpness change: nothing slides sideways.
- **Shape:** profile ((1 + cos 2πu) / 2)^k, k = 1 + 3.5 × field: near threshold a soft bump (the fundamental mode), at full field a sharp cone; up to 3 spacings tall.
- **Field and hysteresis**, as the real instability: the field is the backdrop's treble envelope; spikes rise once it passes 0.35 and stay until it falls below 0.22. Their height follows a slow envelope, slower than the backdrop's envelope family on purpose: it eases toward the section's treble peak (held, let go over 0.6 s) over about 0.3 s, and settles over about 0.6 s. So the spikes change with sections, not with each hat.
- **Stereo:** the field is stronger on the side the treble is panned to (× (1 + 0.5 × pan × side)): only the height changes.
- **Material:** ink (the ground darkened; the back row darker still), a lavender sheen on one flank only (the left, strengthening up the spike), no pink or mauve fill and no outline along the tips, so it reads as glossy fluid, not a second spectrum line.
- **The wax** keeps 0.1's rim: no spikes.

**Scope:** a third value of the `sparks` option ("glints" stays the default, "soft", now "rosensweig"), drawn on the open floor (either lit backdrop); on other layouts it falls back to glints. 0.1 unchanged.

**For Claude Code:** `src/visuals/rosensweig.rs` (the gate, the held peak and the slow envelope on the CPU, and a copy of the geometry for its tests), `halo.rs` (the field, the pan and an open-floor flag as uniforms), and `halo.wgsl`'s `pool()`, skipped above the pool's highest possible tip. Option value `sparks: "rosensweig"`.
