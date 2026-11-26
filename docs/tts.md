# Text to speech: read aloud and "my voice"

**Status:** engine chosen and benchmarked; integration is planned for Milestone 3.

## Engine: Pocket TTS (Kyutai)

Chosen after comparing three engines that run on CPU and can clone voices, all tested
on the reference laptop with the same script and the same voice sample
(full numbers in [benchmarks.md](benchmarks.md#text-to-speech)).

| Engine | Speed (render ÷ audio) | Peak RAM | Weights | Listening test |
|---|---|---|---|---|
| **Pocket TTS** (pre-exported voice) | **0.92×** (faster than real time) | **0.94 GB** | Small | **Preferred** |
| MOSS-TTS-Nano | 3.1× | 5.2 GB | Medium | Worse |
| Chatterbox Turbo | 7.5× | 6.1 GB | 4.04 GB | Not chosen (too heavy) |

See [ADR 0006](decisions/0006-pocket-tts.md).

## Two models

| Use | Model | Gated? | Shipped how |
|---|---|---|---|
| Read aloud and accessibility (built-in voices) | `kyutai/pocket-tts-without-voice-cloning` | No | Default download for `lite`+ tiers |
| "My voice" (content creation) | `kyutai/pocket-tts` | **Yes**: the user accepts Kyutai's terms | Opt-in, after a consent step |

## "My voice": voice profiles

1. **Record** 20–30 s of clean speech (quiet room, mic 15–20 cm away, normal
   speaking tone). Lishkara checks the levels: peak should be around −6 to −1 dB and
   average around −20 to −27 dB, with no clipping.
2. **Clean up:** trim long pauses, high-pass at 70 Hz, normalize loudness. Lishkara uses
   a 20 s reference clip.
3. **Export** a voice profile once:
   `pocket-tts export-voice ref.wav my-voice.safetensors` (12 MB).
   Generating from the profile is ~25% faster than from the WAV each time.
4. Pick "My voice" from the voice list like any other voice.

Lessons from testing:
- A muted or 5%-volume mic produces silence or a recording too quiet to clone
  well. The recorder must check the levels and show a warning.
- The reference clip's speaking **pace** carries over to the output.

## Licensing and consent

| Part | License | Obligation |
|---|---|---|
| Pocket TTS code | MIT | Keep the notice |
| Pocket TTS weights (both models) | CC-BY-4.0 | **Credit Kyutai** (shown on the [credits](credits.md) page) |
| Voice-cloning model | + Kyutai's acceptable-use terms | Only clone your own voice or voices with explicit consent; never pass generated audio off as a genuine recording |

Lishkara's consent step, before downloading the cloning model:

> ☐ I will only create voices of myself, or of people who gave me explicit
> permission, and I won't present generated speech as a genuine recording.

For content creators, Lishkara's docs recommend **disclosing AI narration**. Major
video platforms require labeling realistic synthetic audio anyway.
