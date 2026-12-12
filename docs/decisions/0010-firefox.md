# 0010: Firefox as the default browser

- **Status:** Accepted
- **Date:** 2026-12-12

## Context

[0007](0007-chrome-with-sync.md) chose Google Chrome for Google account sync.
But Chrome isn't in Arch's repositories, and its license doesn't allow
Lishkara's package repository to rebuild and pass it on, so the installer
couldn't install it the way it installs everything else. The browser must
come with the system, sync, and be tuned for battery and memory.

## Decision

Ship **Firefox** from Arch's repositories, with **uBlock Origin**
(`firefox-ublock-origin`), set up system-wide by the `lishkara` package
through Firefox's policies (`/etc/firefox/policies/policies.json`). Sync is
Firefox's own (a Mozilla account).

## Alternatives considered

- **Google Chrome:** no Arch package, can't be redistributed.
- **Chromium:** in Arch's repositories, but no Google sync since 2021.

## Consequences

- One install path for everything; Firefox updates come with the system.
- People who sync with a Google account install Chrome themselves.
- Supersedes 0007.
