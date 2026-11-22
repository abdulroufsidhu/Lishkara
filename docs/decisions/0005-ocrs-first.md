# 0005: ocrs as the first OCR engine

- **Status:** Accepted
- **Date:** 2026-11-23

## Context

OCR is the first and cheapest intelligence feature. It must be small,
fast and easy to ship, including on the `essential` tier.

## Decision

Use **ocrs** (pure Rust, RTen runtime, ~10 MB of models) as the Milestone 1
engine, behind the internal engine interface.

## Alternatives considered

- **PP-OCRv5 via `oar-ocr`:** more languages (Arabic, Urdu, CJK), but it needs the
  native ONNX Runtime library, which isn't packaged on the reference system.
  Planned as a second engine.
- **Tesseract:** installed on many systems, but older (non-neural layout), with lower
  accuracy on screenshots and UI text.
- **A vision-language model:** measured at 67 s and 3.4 GB for one screenshot
  description; far too slow for copy-paste.

## Consequences

- Latin-script text only in Milestone 1.
- No native dependencies, so it builds anywhere Rust builds.
