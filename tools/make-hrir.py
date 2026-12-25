"""Builds app/sound/kemar_44.wav and kemar_48.wav, the 7.1 headphone impulse responses that ship with the app.

Source: MIT KEMAR (Gardner & Martin, MIT Media Lab, 1994), SOFA file from sofacoustics.org (mit_kemar_normal_pinna.sofa).
The dummy head's own colour is removed (diffuse-field equalisation), so stereo tone stays close to neutral and only direction is
added. Channel order is HeSuVi's 14-channel one, the order config text in soundmode/surround71.txt expects.

    pip install h5py numpy scipy
    python tools/make-hrir.py mit_kemar_normal_pinna.sofa app/sound
"""
import sys
from pathlib import Path
import h5py, numpy as np
from scipy.io import wavfile
from scipy.signal import resample_poly

N = 4096
SPEAKERS = {"L": 30, "R": 330, "C": 0, "SL": 90, "SR": 270, "RL": 135, "RR": 225}   # azimuth in degrees, anticlockwise
ORDER = [("L", 0), ("L", 1), ("SL", 0), ("SL", 1), ("RL", 0), ("RL", 1), ("C", 0), ("R", 1), ("R", 0), ("SR", 1), ("SR", 0),
         ("RR", 1), ("RR", 0), ("C", 1)]                                              # (speaker, ear: 0 left, 1 right)


def min_phase(mag):
    """Minimum-phase impulse response of a magnitude spectrum (N/2+1 bins)."""
    log = np.log(np.maximum(mag, 1e-6))
    cep = np.fft.irfft(log, N)
    cep[1:N // 2] *= 2
    cep[N // 2 + 1:] = 0
    return np.fft.irfft(np.exp(np.fft.rfft(cep)), N)


def smooth(mag, octaves=1 / 6):
    f = np.arange(len(mag))
    out = mag.copy()
    for i in range(1, len(mag)):
        a, b = int(i / 2 ** (octaves / 2)), int(np.ceil(i * 2 ** (octaves / 2))) + 1
        out[i] = np.sqrt(np.mean(mag[max(a, 1):b] ** 2))
    out[0] = out[1]
    return out


def main(src, dst):
    with h5py.File(src) as h:
        ir, pos, fs = h["Data.IR"][:], h["SourcePosition"][:], int(h["Data.SamplingRate"][0])
    spec = np.abs(np.fft.rfft(ir, N, axis=2))
    w = np.cos(np.radians(pos[:, 1]))                       # rings near the top hold fewer directions per area
    diffuse = smooth(np.sqrt(np.einsum("m,mrf->f", w, spec ** 2) / (w.sum() * 2)))
    f = np.fft.rfftfreq(N, 1 / fs)
    inv = 1 / diffuse
    lo, hi = np.searchsorted(f, 150), np.searchsorted(f, 15000)
    inv[:lo] = inv[lo]                                      # the 1994 loudspeaker had no deep bass: do not boost noise there
    inv[hi:] = inv[hi]
    eq = min_phase(inv)
    out = np.zeros((1024, 14))
    for ch, (name, ear) in enumerate(ORDER):
        i = np.argmin(np.hypot((pos[:, 0] - SPEAKERS[name] + 180) % 360 - 180, pos[:, 1]))
        y = np.fft.irfft(np.fft.rfft(ir[i, ear], 2 * N) * np.fft.rfft(eq, 2 * N))[:1024]
        # below the loudspeaker's range a head casts no shadow: carry the level at 200 Hz down to 0 Hz
        s = np.fft.rfft(y, N); k = np.searchsorted(f, 200)
        s[:k] = np.abs(s[k]) * np.exp(1j * np.angle(s[k]) * np.arange(k) / k)
        out[:, ch] = np.fft.irfft(s, N)[:1024]
    out[-128:] *= np.linspace(1, 0, 128)[:, None] ** 2
    # level: front left + right playing the same mid tone comes out as loud as it went in
    s = np.abs(np.fft.rfft(out[:, 0] + out[:, 8], N)); m = (f > 300) & (f < 2000)
    out /= np.sqrt(np.mean(s[m] ** 2))
    dst = Path(dst)
    wavfile.write(dst / "kemar_44.wav", 44100, out.astype(np.float32))
    wavfile.write(dst / "kemar_48.wav", 48000, (resample_poly(out, 160, 147, axis=0) * 147 / 160).astype(np.float32))
    for a, b, t in ((0, 8, "front L+R"), (6, 13, "centre"), (2, 3, "side, near/far")):
        for fc in (60, 200, 1000, 4000, 10000):
            j = np.searchsorted(f, fc); x, y = (20 * np.log10(abs(np.fft.rfft(out[:, c], N)[j])) for c in (a, b))
            print(f"{t:16} {fc:6} Hz  {x:6.1f}  {y:6.1f} dB")


if __name__ == "__main__":
    main(*sys.argv[1:3])
