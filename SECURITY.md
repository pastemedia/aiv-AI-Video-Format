# Security

This release candidate is for trusted local projects. Resource limits and hashes detect
many malformed inputs but do not establish authenticity or complete isolation.
Use a trusted PATH for FFmpeg and desktop dialog tools. Keep private source, prompts and
assets out of files you distribute. All source and used assets are embedded.

Report suspected security issues privately to the repository maintainer.
Use GitHub private vulnerability reporting if enabled. Avoid public uploads
of malicious samples, credentials or confidential documents.

Studio listens on a randomly assigned loopback port. Treat the printed URL
as private. Studio uses a per-launch path and checks the Host and POST
Origin. The editor has no remote dependencies. Save downloads through your
browser. Stop the local session with Ctrl+C after editing.

Video import runs local FFmpeg and ffprobe on selected media. Keep both
updated. Autosave stores complete projects under the recovery directory
described in [the Studio guide](docs/studio.md). Use a private folder and
remove old copies when they are no longer needed.
