"""Record a local BenchUp web build. No build, deployment or network TTS."""
import argparse
import json
import math
import os
import shutil
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import wave

from piper_tts import PiperVoice, SynthesisConfig

from video_paths import DIST, ENV, OUTPUT, ROOT, destination

FFMPEG = ENV / "bin" / "ffmpeg"
FPS = 30


def narration(board, model, tmp):
    """Quantize scene boundaries to video frames, never clip a line of speech."""
    voice = PiperVoice.load(model)
    rate = voice.config.sample_rate
    config = SynthesisConfig(length_scale=1.03, sentence_silence=0.16)
    frames = 0
    with wave.open(str(tmp / "voice.wav"), "wb") as output:
        output.setparams((1, 2, rate, 0, "NONE", ""))
        for scene in board["scenes"]:
            text = scene["text"].strip()
            minimum = float(scene["duration"])
            if not text or not 0 < minimum <= 300:
                raise ValueError(f"Invalid text or duration for {scene['id']}")
            speech = b"".join(c.audio_int16_bytes for c in voice.synthesize(text, config))
            if not speech:
                raise ValueError(f"No speech for {scene['id']}")
            lead = round(0.38 * rate)
            samples = len(speech) // 2
            duration = max(minimum, (samples + lead) / rate + 0.55)
            count = math.ceil(duration * FPS)
            scene["duration"] = count / FPS
            frames += count
            end = round(frames * rate / FPS)
            output.writeframesraw(bytes(lead * 2) + speech)
            output.writeframesraw(bytes((end - output.tell()) * 2))
            print(f"{scene['id']}  {samples / rate:.2f} s voice / {count / FPS:.2f} s video", flush=True)
    return frames / FPS


def capture(board, dist, tmp):
    timed = tmp / "timed.json"
    timed.write_text(json.dumps(board, ensure_ascii=False), encoding="utf-8")
    env = dict(os.environ, TMPDIR=str(tmp), PYTHONDONTWRITEBYTECODE="1")
    subprocess.run([sys.executable, "-B", ROOT / "capture.py", "--dist", dist,
                    "--storyboard", timed, "--out", tmp / "silent.mp4"],
                   cwd=ROOT, env=env, check=True)


def mix(tmp, music, gain, length, out, *, language="fra",
        title="BenchUp | De la conception au plan de débit"):
    filters = (
        "[1:a]highpass=f=65,loudnorm=I=-19:TP=-2:LRA=7,aresample=48000,"
        "pan=stereo|c0=c0|c1=c0[voice];"
        f"[2:a]atrim=duration={length},asetpts=PTS-STARTPTS,"
        f"loudnorm=I=-38:TP=-9:LRA=7,aresample=48000,volume={gain}dB,"
        f"afade=t=in:d=0.4,afade=t=out:st={length-1.2}:d=1.2[bed];"
        "[voice][bed]amix=inputs=2:duration=first:normalize=0,"
        "alimiter=limit=0.87:level=0:latency=1[audio]"
    )
    subprocess.run([FFMPEG, "-v", "error", "-nostdin", "-i", tmp / "silent.mp4",
                    "-i", tmp / "voice.wav", "-stream_loop", "-1", "-i", music,
                    "-filter_complex", filters, "-map", "0:v:0", "-map", "[audio]",
                    "-c:v", "copy", "-c:a", "aac", "-b:a", "160k", "-ac", "2",
                    "-t", str(length), "-movflags", "+faststart",
                    "-metadata", f"title={title}",
                    "-metadata:s:a:0", f"language={language}", out], check=True)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--dist", type=Path, default=DIST, help="Existing local web build (default: repository dist/)")
    p.add_argument("--storyboard", type=Path, default=ROOT / "storyboard.json")
    p.add_argument("--model", type=Path, default=ROOT / "models/fr_FR-siwis-medium.onnx")
    p.add_argument("--music", type=Path, default=ROOT / "audio/atelier.wav")
    p.add_argument("--music-gain", type=float, default=-3, help="dB after normalization")
    p.add_argument("--out", type=Path, default=OUTPUT / "BenchUp.mp4")
    p.add_argument("--replace", action="store_true", help="Replace an existing MP4 on success")
    args = p.parse_args()
    dist = args.dist.resolve()
    if not (dist / "index.html").is_file() or not any(dist.glob("*.wasm")):
        p.error("Select a BenchUp dist containing index.html and WebAssembly.")
    try:
        out = destination(args.out, dist)
    except ValueError as error:
        p.error(str(error))
    if out.exists() and not args.replace:
        p.error("Output exists. Choose another --out or use --replace.")
    if not -80 <= args.music_gain <= 15:
        p.error("Choose a music gain between -80 and +15 dB.")
    for file in (args.storyboard, args.model, Path(str(args.model) + ".json"), args.music, FFMPEG):
        if not file.is_file():
            p.error(f"Missing file {file}. Check the installation and input paths.")
    board = json.loads(args.storyboard.read_text(encoding="utf-8"))
    if not board.get("scenes"):
        p.error("Empty storyboard.")
    out.parent.mkdir(parents=True, exist_ok=True)
    print(f"Recording {dist}", flush=True)
    # A Chromium profile can fill a small /tmp on a headless host.
    scratch = os.environ.get("TMPDIR")
    if not scratch and os.access("/dev/shm", os.W_OK) and shutil.disk_usage("/dev/shm").free > 2**30:
        scratch = "/dev/shm"
    with (TemporaryDirectory(prefix="benchup-film-", dir=scratch) as work,
          TemporaryDirectory(dir=out.parent) as stage):
        tmp = Path(work)
        length = narration(board, args.model, tmp)
        capture(board, dist, tmp)
        ready = Path(stage) / "ready.mp4"
        mix(tmp, args.music.resolve(), args.music_gain, length, ready)
        if args.replace:
            ready.replace(out)
        else:
            os.link(ready, out)
    print(f"{out}  ({length:.2f} s)")


if __name__ == "__main__":
    main()
