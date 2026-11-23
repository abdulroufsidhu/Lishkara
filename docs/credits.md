# Credits and third-party licenses

**Noor itself** is licensed under the GNU General Public License v3.0 or later
(`GPL-3.0-or-later`); see [LICENSE](../LICENSE). Every source file carries an
`SPDX-License-Identifier` header.

All dependencies below use licenses compatible with GPL-3.0 (MIT, Apache-2.0,
LGPL-2.1+). Model weights are data, not linked code; they're distributed under
their own licenses and downloaded separately.

Noor builds on the work below. The model list is generated from the model
catalog (`license` field) once the catalog is complete; until then it's
maintained by hand.

## Models

| Model | Author | License | Used for | Status |
|---|---|---|---|---|
| ocrs text detection + recognition | Robert Knight | MIT OR Apache-2.0 | OCR | In use |
| Pocket TTS / Pocket TTS without voice cloning | Kyutai | CC-BY-4.0 (+ acceptable-use terms for the cloning model) | Read aloud, "my voice" | Planned |
| Qwen3 1.7B (GGUF by Unsloth) | Alibaba Qwen team | Apache-2.0 | Explain, long input | In use |
| Ternary Bonsai 1.7B | PrismML | Apache-2.0 | Explain, short input | In use |
| Ternary Bonsai 4B | PrismML | Apache-2.0 | Explain, optional quality model | Optional |
| Ternary Bonsai 8B, Ternary Bonsai 2 9B | PrismML | Apache-2.0 | Quality mode, image description | Planned |

**Attribution required by CC-BY-4.0:** *Voice synthesis by Pocket TTS, Kyutai
(CC-BY-4.0).*

## Key libraries

| Library | License | Used by |
|---|---|---|
| gtk4-rs, libadwaita-rs | MIT | noor-shell |
| GTK 4, libadwaita, gtk4-layer-shell | LGPL-2.1+ / LGPL-2.1+ / MIT | noor-shell |
| libcosmic, iced (COSMIC fork) | MPL-2.0 / MIT | noor-assist |
| zbus | MIT | all D-Bus code |
| tokio | MIT | noor-assistd, noorctl |
| ocrs, rten | MIT OR Apache-2.0 | noor-assistd |
| llama.cpp (PrismML fork, `llama-server`) | MIT | text model engine (separate program) |
