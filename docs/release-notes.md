Working prototype of the Omega AIV single-file format. Includes the compiler, CPU renderer, strict validator, metadata inspection, guarded color patch, documentation and silent sunrise demo.

On Windows x64, extract the ZIP and run these commands from PowerShell inside the folder.

```powershell
.\aiv.exe validate examples/output/sunrise.aiv --strict --json
.\aiv.exe render examples/output/sunrise.aiv --at 5s --out frame.png
.\aiv.exe edit examples/output/sunrise.aiv --patch examples/sunrise/red.json --out red.aiv
```

For Linux x64, use ./aiv instead of .\aiv.exe. Packages are unsigned native builds from GitHub Actions. For macOS, select the matching processor architecture. Verify the downloads against SHA256SUMS.

Use trusted inputs only. This build supports a compiler-specific subset of the draft format. MP4 export requires local FFmpeg with libx264. The play command pre-renders a temporary video and launches FFplay. Audio, native desktop transport, Studio, AI and 3D remain future work.
