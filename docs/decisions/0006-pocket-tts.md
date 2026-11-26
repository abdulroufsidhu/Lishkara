# 0006: Pocket TTS for speech and voice cloning

- **Status:** Accepted
- **Date:** 2026-11-22

## Context

Two needs: read aloud (accessibility) and realistic narration in the user's own
voice for social media, both on CPU, as small as possible, with no licensing
problems.

## Decision

Use **Kyutai Pocket TTS**: the ungated model for built-in voices, and the gated
cloning model as an opt-in with a consent step. Voices are stored as exported
profiles (12 MB).

## Alternatives considered

Measured on the reference laptop ([benchmarks](../benchmarks.md#text-to-speech)):

- **MOSS-TTS-Nano** (Apache-2.0): 3.1× slower than real time, 5.2 GB peak RAM,
  and it sounded worse in a listening test.
- **Chatterbox Turbo** (MIT): 7.5× slower than real time, 6.1 GB peak RAM,
  4 GB of weights.
- **Kokoro-82M:** excellent and fast, but cannot clone voices.
- **Fish Speech, OmniVoice:** non-commercial licenses.

## Consequences

- CC-BY-4.0 requires attribution to Kyutai (credits page, and recommended in video
  descriptions).
- Kyutai's acceptable-use terms: own or consented voices only; never pass
  generated audio off as genuine. Lishkara's consent step states this.
