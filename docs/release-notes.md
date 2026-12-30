Studio now supports draggable keyframes, splitting animation segments,
visual layer and audio trimming, scene dissolves and wipes, local video
import and automatic recovery of valid edits.

Extract the archive and start aiv-studio.exe on Windows or ./aiv-studio
on macOS and Linux. Keep the launcher running. Open timeline.aiv to try
the new tools. See docs/studio.md for recovery locations and import limits.

Video import needs FFmpeg and ffprobe on PATH. Clips up to 30 seconds
are converted to 30 fps JPEG frames up to 720p with a separate PCM track.
The original video stays outside the package. Player and Studio can play
the embedded media offline. MP4 export uses FFmpeg.

Includes Studio, native player, CLI and four examples. Linux player and
CLI require SDL2. The tools read earlier samples. Use 0.5 to open new
files. Packages are unsigned. Use trusted projects only.
