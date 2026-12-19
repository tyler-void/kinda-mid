"""Shared pieces of kinda-mid's beat-tracking Phase 0: the model, the exportable attention, the
log-mel exactly as beat_this_live computes it, and the sliding-window loop an app would run."""

import pathlib

import numpy as np
import soxr
import torch
import torch.nn.functional as F

from beat_this.inference import load_model
from beat_this.model import roformer
from beat_this.preprocessing import LogMelSpect, load_audio

HERE = pathlib.Path(__file__).resolve().parent
CHECKPOINT = HERE / "checkpoints" / "beat_this_live_zero.ckpt"
WINDOW = 512  # frames the model sees at once: 10.24 s at 50 fps
TOLERANCE = 3  # frames at the end of the window left empty (ShiftTolerantBCELoss, as in the repo)
SAMPLE_RATE = 22050
FPS = 50

_flex_forward = roformer.Attend.forward


def _sdpa_forward(self, q, k, v, use_kv_cache=False):
    """The cache-free sliding-window attention without flex_attention, which exporters cannot
    trace: the same mask (key k visible to query q when q - W <= k <= q) as a boolean mask on
    scaled_dot_product_attention, at its default 1/sqrt(d) scale, as flex_attention uses."""
    if self.sw_attention_window_size > 0 and not use_kv_cache:
        q_idx = torch.arange(q.shape[2], device=q.device)[:, None]
        k_idx = torch.arange(k.shape[2], device=k.device)[None, :]
        mask = (k_idx <= q_idx) & (k_idx >= q_idx - self.sw_attention_window_size)
        return F.scaled_dot_product_attention(q, k, v, attn_mask=mask)
    return _flex_forward(self, q, k, v, use_kv_cache=use_kv_cache)


def use_exportable_attention(enabled: bool = True):
    roformer.Attend.forward = _sdpa_forward if enabled else _flex_forward


def model():
    return load_model(str(CHECKPOINT), "cpu").eval()


class Logits(torch.nn.Module):
    """The model as ONNX sees it: log-mel [1, 512, 128] in, beat and downbeat logits [1, 512] out."""

    def __init__(self, inner):
        super().__init__()
        self.inner = inner

    def forward(self, logmel):
        out = self.inner(logmel)
        return out["beat"], out["downbeat"]


_spect = LogMelSpect(device="cpu")


def logmel(signal: np.ndarray, sr: int) -> torch.Tensor:
    """beat_this_live's own path (Audio2Frames.signal2spect): mono mix, soxr to 22050 Hz, then
    torchaudio MelSpectrogram (n_fft 1024, hop 441, 30-11000 Hz, 128 Slaney mels, norm None,
    normalized frame_length, power 1, centred STFT) and log1p(1000 x). Returns [T, 128]."""
    if signal.ndim == 2:
        signal = signal.mean(1)
    if sr != SAMPLE_RATE:
        signal = soxr.resample(signal, in_rate=sr, out_rate=SAMPLE_RATE)
    with torch.inference_mode():
        return _spect(torch.tensor(signal, dtype=torch.float32))


def resampled(path) -> np.ndarray:
    signal, sr = load_audio(str(path))
    if signal.ndim == 2:
        signal = signal.mean(1)
    if sr != SAMPLE_RATE:
        signal = soxr.resample(signal, in_rate=sr, out_rate=SAMPLE_RATE)
    return signal.astype(np.float32)


def stream(run, spect: np.ndarray, reset_at=(), window_size: int = WINDOW):
    """The repo's emulated_streaming_predict without its real-time sleep: one new frame per step,
    slid into the window at WINDOW - TOLERANCE - 1, its logits read back from the same place.
    `run(window) -> (beat, downbeat)` takes a [1, WINDOW, 128] float32 array. `reset_at` lists
    frames before which the window is cleared (a song change). Returns beat, downbeat [T]."""
    real = window_size - TOLERANCE
    window = np.zeros((1, window_size, spect.shape[1]), dtype=np.float32)
    beat = np.empty(len(spect), dtype=np.float32)
    downbeat = np.empty(len(spect), dtype=np.float32)
    resets = set(reset_at)
    for t, frame in enumerate(spect):
        if t in resets:
            window[:] = 0.0
        window[0, : real - 1] = window[0, 1:real]
        window[0, real - 1] = frame
        b, d = run(window)
        beat[t], downbeat[t] = b[0, real - 1], d[0, real - 1]
    return beat, downbeat
