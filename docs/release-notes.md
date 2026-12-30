Audio preview release of the Omega AIV single-file format. Includes the compiler, CPU renderer, strict validator, metadata inspection, guarded color patch, documentation and the new audio sync demo.

Import 48 kHz PCM16 mono or stereo WAV files, mix overlapping clips with gain
and fades, and export a stereo WAV without external dependencies. Use the new
sync.mp4 to check the click at 1.5 seconds. The included v0.1 sunrise.aiv
remains readable. New packages require v0.2.

On Windows x64, extract the ZIP and run these commands from PowerShell inside the folder.

```powershell
.\aiv.exe validate examples/output/sync.aiv --strict --json
.\aiv.exe render examples/output/sync.aiv --out mix.wav
.\aiv.exe edit examples/output/sunrise.aiv --patch examples/sunrise/red.json --out red.aiv
```

For Linux x64, use ./aiv instead of .\aiv.exe. Packages are unsigned native builds from GitHub Actions. For macOS, select the matching processor architecture. Verify the downloads against SHA256SUMS.

Use trusted inputs only. This build supports a compiler-specific subset of the draft format. MP4 export requires local FFmpeg with libx264 and AAC for audio. The play command pre-renders a temporary video and launches FFplay. Native desktop transport, Studio, AI and 3D remain future work.
