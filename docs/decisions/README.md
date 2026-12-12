# Architecture decision records

Each record captures one decision, the context at the time, and its
consequences. Records are never deleted. If a decision changes, a new record
supersedes the old one.

| # | Decision | Status |
|---|---|---|
| [0001](0001-arch-and-systemd.md) | Arch Linux + systemd as the base | Accepted |
| [0002](0002-rust.md) | Rust for services and the shell | Accepted |
| [0003](0003-gtk4-shell.md) | Own GTK4 + layer-shell shell on an existing compositor | Accepted |
| [0004](0004-on-demand-assistd.md) | One on-demand model service over D-Bus | Accepted |
| [0005](0005-ocrs-first.md) | ocrs as the first OCR engine | Accepted |
| [0006](0006-pocket-tts.md) | Pocket TTS for speech and voice cloning | Accepted |
| [0007](0007-chrome-with-sync.md) | Google Chrome as the default browser | Superseded by 0010 |
| [0008](0008-model-selection.md) | Automatic, measured model selection with deferred downloads | Accepted |
| [0009](0009-llm-server-child-process.md) | Run the text model as a `llama-server` child process | Accepted |
| [0010](0010-firefox.md) | Firefox as the default browser | Accepted |

New record: copy [template.md](template.md).
