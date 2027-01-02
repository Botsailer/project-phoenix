"""Prepare an optional Windows encoder from an installed imageio-ffmpeg 0.6.0 wheel."""
import gzip
import hashlib
from pathlib import Path
import imageio_ffmpeg

dest = Path(__file__).resolve().parent
data = Path(imageio_ffmpeg.get_ffmpeg_exe()).read_bytes()
if hashlib.sha256(data).hexdigest() != (dest / "ffmpeg.sha256").read_text().strip():
    raise SystemExit("Expected the pinned Windows x64 FFmpeg 7.1 build")
(dest / "ffmpeg.exe.gz").write_bytes(gzip.compress(data, compresslevel=6, mtime=0))
