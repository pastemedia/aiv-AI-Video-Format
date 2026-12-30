Omega AIV now includes a native desktop player and the six-second Orbit example.
Download the archive for your system, extract it and launch aiv-player.exe
on Windows or ./aiv-player on macOS or Linux. Drop examples/output/orbit.aiv
into the window. Space pauses, Left and Right step, F toggles fullscreen,
L loops, M mutes and O opens another file. Drag the timeline to seek.

Author self-contained SVG images and animate rotation, scale and opacity.
These builds also open 0.1 and 0.2 projects. New files require the 0.3 reader.

The packages are unsigned. Use trusted files. Linux needs the SDL2 runtime
and a file picker such as Zenity for the Open dialog. MP4 export requires
FFmpeg. Native playback works without FFmpeg. See README for supported
commands and docs/alpha.md for graphics limits.
