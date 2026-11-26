# Development

## Prerequisites

| Need | Arch package / source |
|---|---|
| Rust 1.100 | Pinned in `rust-toolchain.toml`; any `rustup` install picks it up automatically. Make sure `~/.cargo/bin` is on your `PATH` |
| GTK4 ≥ 4.14, libadwaita ≥ 1.5 | `gtk4`, `libadwaita` |
| gtk4-layer-shell | `gtk4-layer-shell` |
| Screenshot tools (OCR) | `grim`, `slurp` |
| Clipboard | `wl-clipboard` |
| Notifications | `libnotify` (`notify-send`) |
| A wlroots/Hyprland compositor | Hyprland (Omarchy) for development |

## Build

```sh
cargo build --release     # all crates (first run installs the pinned toolchain)
cargo test                # unit tests
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

Binaries land in `target/release/`: `lishkara-assistd`, `lishkaractl`, `lishkara-hwprobe`,
`lishkara-shell`, `lishkara-assist`.

The text model server is built separately (needs `cmake` and a C++ compiler,
~5 minutes):

```sh
scripts/build-llama.sh                     # clones the pinned PrismML fork commit
LLAMA_SRC=~/src/llama.cpp scripts/build-llama.sh   # or build an existing checkout
```

Debug builds still compile dependencies with `opt-level = 3` (see the root
`Cargo.toml`), because OCR inference in unoptimized code is unusably slow.

### Network trouble

If `cargo` or `rustup` downloads time out while other sites work, your
connection to the Fastly CDN may be failing (`static.rust-lang.org`,
`static.crates.io` and PyPI all sit behind it). Check with
`curl -sI https://static.crates.io/` and retry later. Setting
`CARGO_NET_RETRY=10` helps on flaky connections.

## Running without installing

Everything runs from the build directory. Nothing needs to be installed system-wide
to try it.

```sh
# Terminal 1: the model service in the foreground, with logs
RUST_LOG=debug ./target/release/lishkara-assistd

# Terminal 2: clients
./target/release/lishkaractl models install ocr   # one-time model download
./target/release/lishkaractl ocr                  # select a region → clipboard
./target/release/lishkaractl status
./target/release/lishkara-hwprobe
```

When `lishkara-assistd` is already on the bus (started by hand), clients use it.
Otherwise, if it's installed (below), D-Bus starts it automatically.

## Installing for your user (D-Bus activation + systemd)

```sh
./scripts/install-user.sh     # builds, copies binaries to ~/.local/bin, installs
                              # the systemd user unit, the D-Bus activation file,
                              # and ~/.config/lishkara/lishkara.toml (only if missing)
./scripts/uninstall-user.sh   # removes all of the above (keeps config + models)
./scripts/uninstall-user.sh --purge   # also deletes config and models
```

After installing, any D-Bus call starts the service:

```sh
lishkaractl status                               # starts lishkara-assistd if needed
systemctl --user status lishkara-assistd         # see it running
journalctl --user -u lishkara-assistd -f         # follow its logs
```

## Testing the idle lifecycle quickly

```sh
printf '[assist]\nengine_idle_seconds = 20\nexit_idle_seconds = 40\n' > /tmp/idle.toml
LISHKARA_CONFIG=/tmp/idle.toml RUST_LOG=lishkara_assistd=debug lishkara-assistd &
lishkaractl ocr --file some.png
# expect: loading → ready → (≈20–35 s) unloaded → (≈40–55 s) "idle; exiting"
```

## Running the shell safely

`lishkara-shell` is a separate layer-shell bar. It does **not** replace or stop
your current bar (e.g. Omarchy's), and closing it brings nothing down.

```sh
./target/release/lishkara-shell --position bottom   # avoids overlapping a top bar
```

Stop it with `Ctrl+C` in its terminal, or `pkill lishkara-shell`.

GTK inspector (live CSS editing): `GTK_DEBUG=interactive ./target/release/lishkara-shell`.

## Repository conventions

- Default branch: `master`.
- Workspace crates live in `crates/`. Shared dependency versions live in the root
  `Cargo.toml` under `[workspace.dependencies]`.
- Every user-visible behavior change updates the relevant doc in `docs/`.
- Design decisions get an ADR in `docs/decisions/` (copy `template.md`).
