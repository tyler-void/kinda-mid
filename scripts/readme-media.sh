#!/usr/bin/env bash
# The README's media: a HiDPI still as the hero, and a short H.264 video uploaded to GitHub as an
# attachment (a video in the repo does not render as a player). Neither is committed by this script.
#
#   scripts/readme-media.sh record          capture a screen region to media-src/raw.mkv
#   scripts/readme-media.sh check           frames, duration, profile, dropped (repeated) frames
#   scripts/readme-media.sh sheet [A] [B]   media-src/sheet.png: a frame per second from A to B s
#   scripts/readme-media.sh still T         media-src/kinda-mid.png: the frame at T s, full size
#   scripts/readme-media.sh video           media-src/kinda-mid.mp4: 30 fps, 1280 px, two-pass
#
# Environment:
#   GEOM      capture region "x,y WxH" (default: pick it with slurp). Cover the whole window, from
#             the spectrum's frequency labels to the bottom of the stereometer.
#   OUTPUT    record a whole output instead of a region. Best: kinda-mid alone in a headless
#             Wayfire (WLR_BACKENDS=headless, its own config with no [autostart]), recorded with
#             WAYLAND_DISPLAY set to its socket and OUTPUT=HEADLESS-1, so nothing on the desktop
#             (notifications, workspace switches, other windows) can get into the take.
#   AUDIO     record: a monitor source to record too (default: none). The music must be free to
#             publish. List sources with: pactl list short sources | grep monitor
#   LOSSLESS  record: 1 for lossless RGB (libx264rgb crf 0). On gloriousarch it repeats ~17% of
#             frames at 1720x1440; the default, h264_vaapi at qp 16, repeats ~0.3%.
#   START     video: first second of the take to use (default 0).
#   LEN       video: seconds to use (default: the rest of the take).
#   TARGET    video: file size to aim for in bytes (default 9500000, under the 10 MB cap).
#   WIDTH     video: output width (default 1280); never wider than the capture.
#   SONG      video: the original audio file, used instead of the take's own (re-encoded) audio.
#   SONG_AT   video: the song's time (s) at the take's t=0, e.g. found by cross-correlating the
#             take's audio with the song. Without SONG, the take's audio track (if any) is used.
#   ABR       video: audio bitrate in kb/s (default 160), taken out of the TARGET budget.
set -euo pipefail

cd "$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
SRC=${SRC:-media-src}
RAW=${RAW:-$SRC/raw.mkv}
FPS=60
ATTACHMENT_LIMIT=10000000 # GitHub's free-plan video attachment cap, 10 MB.

die() { echo "readme-media: $*" >&2; exit 1; }
need_raw() { [[ -f $RAW ]] || die "no $RAW yet: run 'record' first"; }
size() { stat -c %s "$1"; }
human() { numfmt --to=si --suffix=B "$1"; }
probe() { ffprobe -v error -select_streams v:0 -show_entries "stream=$1" -of csv=p=0 "$RAW"; }
duration() { ffprobe -v error -show_entries format=duration -of csv=p=0 "$RAW"; }

# RGB to 4:2:0 with BT.709 matrix and tags, so browsers and players show the theme's colours.
BT709=(-colorspace bt709 -color_primaries bt709 -color_trc bt709 -color_range tv)

cmd=${1:-}
shift || true
case $cmd in
record)
    mkdir -p "$SRC"
    [[ -e $RAW ]] && die "$RAW exists; move it away first"
    if [[ -n ${OUTPUT:-} ]]; then
        # A whole output, e.g. HEADLESS-1 of a headless compositor (see OUTPUT above).
        args=(-o "$OUTPUT" -r "$FPS" -f "$RAW")
        geom="output $OUTPUT"
    else
        geom=${GEOM:-$(slurp)}
        args=(-g "$geom" -r "$FPS" -f "$RAW")
    fi
    if [[ ${LOSSLESS:-0} == 1 ]]; then
        args+=(-c libx264rgb -p crf=0 -p preset=ultrafast)
    else
        args+=(-c h264_vaapi -d /dev/dri/renderD128 -p rc_mode=CQP -p qp=16)
    fi
    # wf-recorder takes the device only as --audio=DEVICE; "-a DEVICE" records the microphone.
    [[ -n ${AUDIO:-} ]] && args+=("--audio=$AUDIO")
    echo "recording $geom to $RAW; Ctrl+C stops"
    exec wf-recorder "${args[@]}"
    ;;
check)
    need_raw
    frames=$(ffprobe -v error -count_frames -select_streams v:0 \
        -show_entries stream=nb_read_frames -of csv=p=0 "$RAW")
    echo "size:     $(probe width)x$(probe height), $(probe codec_name) $(probe profile), $(probe pix_fmt)"
    echo "frames:   $frames over $(duration)s"
    # -r makes wf-recorder repeat frames to hold 60 fps, so the count alone cannot show drops. While
    # music plays the picture always moves, so a frame (nearly) identical to the one before is one
    # the compositor did not deliver. Nearly: a lossy capture codes a repeat with tiny residue.
    ffmpeg -v error -i "$RAW" -vf "scale=430:-2,format=gray,tblend=all_mode=difference,signalstats,metadata=print:key=lavfi.signalstats.YAVG:file=-" -f null - |
        awk -F= '/YAVG/ { v[n++] = $2 } END {
            asort(v, s); median = s[int(n / 2) + 1]
            for (i = 0; i < n; i++) if (v[i] < 0.15 * median) r++
            printf "repeated: %d of %d frames (%.1f%%)\n", r, n, 100 * r / n
            if (r / n > 0.02) print "-> more than 2% repeated: re-record (try the other encoder)"
        }'
    ;;
sheet)
    need_raw
    from=${1:-0} to=${2:-$(duration)}
    ffmpeg -y -v error -ss "$from" -to "$to" -i "$RAW" \
        -vf "fps=1,scale=430:-2,drawtext=text='%{pts\:hms\:$from}':x=8:y=8:fontsize=20:fontcolor=white:box=1:boxcolor=black@0.6,tile=6x8" \
        -frames:v 1 "$SRC/sheet.png"
    echo "$SRC/sheet.png"
    ;;
still)
    need_raw
    at=${1:?usage: $0 still SECONDS}
    out=$SRC/kinda-mid.png
    # Full capture size: a 1720 px window shows at 860 px wide on a 2x (HiDPI) screen.
    ffmpeg -y -v error -ss "$at" -i "$RAW" -frames:v 1 -update 1 \
        -vf "scale=out_range=full,format=rgb24" -compression_level 9 "$out"
    echo "$out: $(probe width)x$(probe height), $(human "$(size "$out")")"
    ;;
video)
    need_raw
    out=$SRC/kinda-mid.mp4
    start=${START:-0}
    len=${LEN:-$(awk -v d="$(duration)" -v s="$start" 'BEGIN { print d - s }')}
    target=${TARGET:-9500000}
    width=${WIDTH:-1280}
    abr=${ABR:-160}
    ((width < $(probe width))) || width=$(($(probe width) / 2 * 2))
    # Audio: the original song at the matching time, else the take's own track, else none.
    audio=() audio_map=(-an) audio_kbps=0
    if [[ -n ${SONG:-} ]]; then
        song_start=$(awk -v a="${SONG_AT:?SONG_AT is needed with SONG}" -v s="$start" 'BEGIN { printf "%.4f", a + s }')
        audio=(-ss "$song_start" -t "$len" -i "$SONG")
        audio_map=(-map 1:a:0 -c:a aac -b:a "${abr}k")
        audio_kbps=$abr
    elif [[ -n $(ffprobe -v error -select_streams a -show_entries stream=index -of csv=p=0 "$RAW") ]]; then
        audio_map=(-map 0:a:0 -c:a aac -b:a "${abr}k")
        audio_kbps=$abr
    fi
    # The video bitrate that fills the target over the clip, less the audio and 2% for the container.
    kbps=$(awk -v t="$target" -v l="$len" -v a="$audio_kbps" 'BEGIN { printf "%d", t * 8 * 0.98 / l / 1000 - a }')
    graph="fps=30,scale=$width:-2:flags=lanczos:out_color_matrix=bt709:out_range=tv,format=yuv420p"
    video=(-c:v libx264 -preset slow -b:v "${kbps}k" -passlogfile "$SRC/x264" "${BT709[@]}")
    echo "two-pass at ${kbps} kb/s video + ${audio_kbps} kb/s audio over ${len}s, ${width} px wide"
    ffmpeg -y -v error -ss "$start" -t "$len" -i "$RAW" -map 0:v:0 -vf "$graph" -an \
        "${video[@]}" -pass 1 -f null /dev/null
    ffmpeg -y -v error -ss "$start" -t "$len" -i "$RAW" "${audio[@]}" -map 0:v:0 -vf "$graph" \
        "${video[@]}" -pass 2 "${audio_map[@]}" -shortest -movflags +faststart "$out"
    rm -f "$SRC"/x264*.log "$SRC"/x264*.mbtree
    bytes=$(size "$out")
    echo "$out: $(human "$bytes") (limit $(human $ATTACHMENT_LIMIT))"
    ((bytes < ATTACHMENT_LIMIT)) || die "over the limit: lower TARGET or LEN"
    ;;
*)
    sed -n '2,23p' "$0" | sed 's/^# \{0,1\}//'
    [[ -z $cmd ]] || exit 2
    ;;
esac
