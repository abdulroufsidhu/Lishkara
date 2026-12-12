# 0007: Google Chrome as the default browser

- **Status:** Superseded by [0010](0010-firefox.md)
- **Date:** 2026-11-22

## Context

The default browser must support Google account sync, and be tuned for memory
and battery.

## Decision

Ship **Google Chrome**, configured system-wide through managed policies and
launch flags (see [browser.md](../browser.md)).

## Alternatives considered

- **Chromium:** open source, but Google blocked sync for third-party Chromium
  builds in March 2021. Workarounds use Chrome's private API keys against
  Google's terms.

## Consequences

- Chrome is proprietary and comes from Google's repository or the AUR, not
  Arch's official repos.
- Policy names change across Chrome releases and must be verified per release.
