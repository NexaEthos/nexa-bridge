# Verified dependency version splits

The User approved a package-scoped duplicate-version exception. It does not waive vulnerabilities,
yanked crates, license policy, unknown sources, or warnings in workspace code.

Clippy can only exempt package names; `clippy.toml` lists the names actually reported by its cargo
lint. The separate `deny.toml` gate rejects duplicate versions by default and exempts only exact
older versions present in the active dependency graph. A dependency update must recheck both lists;
unused cargo-deny exceptions fail the warning-as-error gate and must be removed.
There is no blanket `allow`, subtree exclusion, or Rust lint suppression.

These splits come from the GUI framework and platform bindings, configuration/code-generation
libraries, and HTTP/cryptographic stacks requiring incompatible major versions. Updating our direct
dependency cannot force those consumers onto an incompatible API. For example, the connector uses
tokio-tungstenite 0.30 while axum requires 0.29.

## Held back on purpose

A transitive crate is held at an older patch (`cargo update -p <crate> --precise <version>`) only when
its newer release would open a split in a package that is not on the approved list. Today:

| Crate | Held at | Why | Released when |
| --- | --- | --- | --- |
| `flate2` | `1.1.9` | `1.1.10` moves to `miniz_oxide` 0.9 while `png` 0.18 still uses 0.8 | `png` (via `ico`, `muda`, `tray-icon`) adopts `miniz_oxide` 0.9 |
| `nix` | `0.31.4` | `os_info` 3.15 (via `auto-launch`) still uses 0.31 | `os_info` adopts `nix` 0.32 |

Dependabot will propose the bump again; the gate's `deny` job refuses it until the row above is
released, and the refusal is the reminder to look.

## Security patch resolution

The lockfile uses `rustix` 1.1.6, the upstream repair for
[RUSTSEC-2026-0486](https://rustsec.org/advisories/RUSTSEC-2026-0486).
The xattr functions now handle zero-length output buffers without marking unwritten bytes
initialized. This is an upstream dependency repair, not evidence of an exploit in the bridge.

`cargo update -p rustix@1.1.5 --precise 1.1.6` changes that package version and checksum.
Cargo also resolves existing consumers to their already-locked `syn` and `windows-sys` versions;
no other package version is changed. Both strict Clippy and cargo-deny pass without changing
the approved exception lists or suppressing an advisory. The former shell-plugin hold is obsolete:
the baseline already uses 2.5.0 and its Windows split is covered by the existing exact exceptions.

## Reproducing the inventory

```sh
cargo metadata --format-version 1 --all-features --locked
cargo tree --duplicates --all-features --target all --depth 1 --no-dedupe --locked
cargo deny --all-features --locked check -D warnings
```

The metadata graph also contains optional dependencies that Clippy examines but cargo-deny prunes
from the enabled graph, notably additional schemars and windows-core generations.
The table records immediate consumers, not a claim that every platform has been built locally.

| Package | Version | Immediate consumers |
| --- | --- | --- |
| `base64` | `0.21.7` | `swift-rs 1.0.9` |
| `base64` | `0.22.1` | `axum 0.8.9` |
| `base64` | `0.23.1` | `hyper-util 0.1.23`, `plist 1.11.0`, `reqwest 0.13.6`, `tauri-codegen 2.8.1`, `tauri-plugin-updater 2.14.1`, `wry 0.58.2` |
| `block-buffer` | `0.10.4` | `digest 0.10.7` |
| `block-buffer` | `0.12.3` | `digest 0.11.3` |
| `cpufeatures` | `0.2.17` | `sha1 0.10.7` |
| `cpufeatures` | `0.3.2` | `aes 0.9.4`, `chacha20 0.10.2`, `sha1 0.11.0`, `sha2 0.11.3` |
| `crypto-common` | `0.1.7` | `digest 0.10.7` |
| `crypto-common` | `0.2.2` | `cipher 0.5.3`, `digest 0.11.3` |
| `digest` | `0.10.7` | `sha1 0.10.7` |
| `digest` | `0.11.3` | `hmac 0.13.0`, `sha1 0.11.0`, `sha2 0.11.3` |
| `dirs` | `6.0.0` | `auto-launch 0.6.1` |
| `dirs` | `7.0.0` | `tauri 2.13.1`, `tauri-build 2.8.1`, `tauri-plugin-updater 2.14.1`, `tray-icon 0.27.0`, `wry 0.58.2` |
| `getrandom` | `0.2.17` | `ring 0.17.14` |
| `getrandom` | `0.3.4` | `governor 0.10.4`, `rand_core 0.9.5`, `tauri 2.13.1`, `tempfile 3.27.0` |
| `getrandom` | `0.4.4` | `jobserver 0.1.35`, `nexa-desktop 1.4.0`, `nexa-link 1.4.0`, `nexa-robot 1.4.0`, `rand 0.10.5`, `secret-service 5.2.0`, `uuid 1.29.3` |
| `hashbrown` | `0.12.3` | `indexmap 1.9.3` |
| `hashbrown` | `0.14.5` | `dashmap 6.2.1` |
| `hashbrown` | `0.16.1` | `governor 0.10.4` |
| `hashbrown` | `0.17.2` | `indexmap 2.15.0` |
| `indexmap` | `1.9.3` | `schemars 0.8.22` |
| `indexmap` | `2.15.0` | `h2 0.4.21`, `plist 1.11.0`, `toml 1.2.3+spec-1.1.0`, `toml_edit 0.20.2`, `toml_edit 0.25.22+spec-1.1.0` |
| `jni` | `0.21.1` | `tao 0.38.0`, `tauri 2.13.1`, `tauri-runtime 2.13.1`, `tauri-runtime-wry 2.14.0`, `wry 0.58.2` |
| `jni` | `0.22.5` | `rustls-platform-verifier 0.7.1` |
| `jni-sys` | `0.3.1` | `jni 0.21.1`, `ndk 0.9.0`, `ndk-sys 0.6.0+11769913` |
| `jni-sys` | `0.4.1` | `jni 0.22.5`, `jni-sys 0.3.1` |
| `r-efi` | `5.3.0` | `getrandom 0.3.4` |
| `r-efi` | `7.2.0` | `getrandom 0.4.4` |
| `rand` | `0.10.5` | `tungstenite 0.30.0` |
| `rand` | `0.9.5` | `governor 0.10.4`, `tungstenite 0.29.0` |
| `rand_core` | `0.10.1` | `chacha20 0.10.2`, `getrandom 0.4.4`, `rand 0.10.5` |
| `rand_core` | `0.9.5` | `rand 0.9.5`, `rand_chacha 0.9.0` |
| `serde_spanned` | `0.6.9` | `toml 0.8.2`, `toml_edit 0.20.2` |
| `serde_spanned` | `1.1.3` | `toml 1.2.3+spec-1.1.0` |
| `sha1` | `0.10.7` | `axum 0.8.9`, `tungstenite 0.29.0` |
| `sha1` | `0.11.0` | `tungstenite 0.30.0` |
| `syn` | `2.0.119` | `derive_more-impl 2.1.1`, `dlopen2_derive 0.4.3`, `enumflags2_derive 0.7.12`, `jni-sys-macros 0.4.1`, `num_enum_derive 0.7.6`, `pear_codegen 0.2.9`, `phf_macros 0.14.0`, `proc-macro2-diagnostics 0.10.1`, `schemars_derive 0.8.22`, `serde_derive_internals 0.29.1`, `serialize-to-javascript-impl 0.1.2`, `tao-macros 0.1.4`, `tauri-codegen 2.8.1`, `tauri-macros 2.8.1`, `thiserror-impl 1.0.69`, `webview2-com-macros 0.8.1`, `windows-implement 0.60.2`, `windows-interface 0.59.3`, `zerocopy-derive 0.8.66` |
| `syn` | `3.0.10` | `async-recursion 1.2.0`, `async-trait 0.1.92`, `cssparser-macros 0.7.1`, `darling_core 0.24.1`, `darling_macro 0.24.1`, `displaydoc 0.2.7`, `foreign-types-macros 0.2.4`, `futures-macro 0.3.34`, `glib-macros 0.22.11`, `gtk3-macros 0.19.0`, `jni-macros 0.22.5`, `serde_derive 1.0.230`, `serde_repr 0.1.21`, `serde_with_macros 3.25.0`, `synstructure 0.14.0`, `thiserror-impl 2.0.31`, `tokio-macros 2.7.2`, `tracing-attributes 0.1.32`, `wasm-bindgen-macro-support 0.2.130`, `yoke-derive 0.8.4`, `zbus_macros 5.19.3`, `zerofrom-derive 0.1.8`, `zerovec-derive 0.11.7`, `zvariant_derive 5.15.1`, `zvariant_utils 4.2.2` |
| `system-deps` | `7.0.8` | `soup3-sys 0.9.0` |
| `system-deps` | `9.0.1` | `atk-sys 0.19.0`, `cairo-sys-rs 0.22.9`, `gdk-pixbuf-sys 0.22.9`, `gdk-sys 0.19.0`, `gdkwayland-sys 0.19.0`, `gdkx11-sys 0.19.0`, `gio-sys 0.22.11`, `glib-sys 0.22.11`, `gobject-sys 0.22.9`, `gtk-sys 0.19.0`, `javascriptcore-rs-sys 2.1.0`, `pango-sys 0.22.11`, `webkit2gtk-sys 3.1.0` |
| `thiserror` | `1.0.69` | `jni 0.21.1`, `ndk 0.9.0` |
| `thiserror` | `2.0.31` | `auto-launch 0.6.1`, `cargo_metadata 0.23.1`, `jni 0.22.5`, `json-patch 5.0.0`, `muda 0.22.3`, `nexa-robot 1.4.0`, `osakit 0.3.1`, `redox_users 0.5.3`, `smappservice-rs 0.1.3`, `tauri 2.13.1`, `tauri-codegen 2.8.1`, `tauri-plugin-autostart 2.7.0`, `tauri-plugin-opener 2.7.3`, `tauri-plugin-shell 2.6.0`, `tauri-plugin-single-instance 2.5.5`, `tauri-plugin-updater 2.14.1`, `tauri-runtime 2.13.1`, `tauri-utils 2.11.1`, `tray-icon 0.27.0`, `tungstenite 0.29.0`, `tungstenite 0.30.0`, `webview2-com-sys 0.39.1`, `wry 0.58.2` |
| `thiserror-impl` | `1.0.69` | `thiserror 1.0.69` |
| `thiserror-impl` | `2.0.31` | `thiserror 2.0.31` |
| `tokio-tungstenite` | `0.29.0` | `axum 0.8.9` |
| `tokio-tungstenite` | `0.30.0` | `nexa-llm-connector 1.4.0` |
| `toml` | `0.8.2` | `figment 0.10.19` |
| `toml` | `1.2.3+spec-1.1.0` | `cargo_toml 1.0.1`, `embed-resource 3.0.12`, `system-deps 7.0.8`, `system-deps 9.0.1`, `tauri-utils 2.11.1`, `tauri-winres 0.3.7` |
| `toml_datetime` | `0.6.3` | `toml 0.8.2`, `toml_edit 0.20.2` |
| `toml_datetime` | `1.1.3+spec-1.1.0` | `toml 1.2.3+spec-1.1.0`, `toml_edit 0.25.22+spec-1.1.0` |
| `toml_edit` | `0.20.2` | `toml 0.8.2` |
| `toml_edit` | `0.25.22+spec-1.1.0` | `proc-macro-crate 3.5.0` |
| `tungstenite` | `0.29.0` | `tokio-tungstenite 0.29.0` |
| `tungstenite` | `0.30.0` | `tokio-tungstenite 0.30.0` |
| `webpki-roots` | `0.26.11` | `tokio-tungstenite 0.30.0` |
| `webpki-roots` | `1.0.12` | `webpki-roots 0.26.11` |
| `windows-link` | `0.100.0` | `jni 0.22.5` |
| `windows-link` | `0.101.0` | `tokio 1.55.1`, `windows-sys 0.101.0` |
| `windows-link` | `0.2.1` | `libloading 0.9.1`, `parking_lot_core 0.9.12`, `windows-core 0.62.2`, `windows-future 0.3.2`, `windows-numerics 0.3.1`, `windows-registry 0.6.1`, `windows-result 0.4.1`, `windows-strings 0.5.1`, `windows-sys 0.61.2`, `windows-targets 0.53.5`, `windows-threading 0.2.1`, `windows-version 0.1.7` |
| `windows-sys` | `0.101.0` | `async-io 2.7.0`, `async-signal 0.2.15`, `dirs-sys 0.5.0`, `polling 3.12.0`, `rustix 1.1.7` |
| `windows-sys` | `0.45.0` | `jni 0.21.1`, `os_pipe 1.2.4` |
| `windows-sys` | `0.52.0` | `ring 0.17.14` |
| `windows-sys` | `0.60.2` | `errno 0.3.15`, `gio-sys 0.22.11`, `muda 0.22.3`, `nu-ansi-term 0.50.3`, `rustls-platform-verifier 0.7.1`, `socket2 0.6.7`, `tauri-plugin-shell 2.6.0`, `tempfile 3.27.0`, `tray-icon 0.27.0`, `uds_windows 1.2.1`, `winapi-util 0.1.11`, `window-vibrancy 0.8.1`, `winreg 0.56.0` |
| `windows-sys` | `0.61.2` | `dbus 0.9.12`, `mio 1.2.6`, `os_info 3.15.0`, `shared_child 1.1.2`, `tauri-plugin-single-instance 2.5.5`, `tauri-plugin-updater 2.14.1`, `windows-native-keyring-store 1.1.0`, `zbus 5.19.3` |
| `windows-targets` | `0.42.2` | `windows-sys 0.45.0` |
| `windows-targets` | `0.52.6` | `windows-sys 0.52.0` |
| `windows-targets` | `0.53.5` | `windows-sys 0.60.2` |
| `windows_aarch64_gnullvm` | `0.42.2` | `windows-targets 0.42.2` |
| `windows_aarch64_gnullvm` | `0.52.6` | `windows-targets 0.52.6` |
| `windows_aarch64_gnullvm` | `0.53.1` | `windows-targets 0.53.5` |
| `windows_aarch64_msvc` | `0.42.2` | `windows-targets 0.42.2` |
| `windows_aarch64_msvc` | `0.52.6` | `windows-targets 0.52.6` |
| `windows_aarch64_msvc` | `0.53.1` | `windows-targets 0.53.5` |
| `windows_i686_gnu` | `0.42.2` | `windows-targets 0.42.2` |
| `windows_i686_gnu` | `0.52.6` | `windows-targets 0.52.6` |
| `windows_i686_gnu` | `0.53.1` | `windows-targets 0.53.5` |
| `windows_i686_gnullvm` | `0.52.6` | `windows-targets 0.52.6` |
| `windows_i686_gnullvm` | `0.53.1` | `windows-targets 0.53.5` |
| `windows_i686_msvc` | `0.42.2` | `windows-targets 0.42.2` |
| `windows_i686_msvc` | `0.52.6` | `windows-targets 0.52.6` |
| `windows_i686_msvc` | `0.53.1` | `windows-targets 0.53.5` |
| `windows_x86_64_gnu` | `0.42.2` | `windows-targets 0.42.2` |
| `windows_x86_64_gnu` | `0.52.6` | `windows-targets 0.52.6` |
| `windows_x86_64_gnu` | `0.53.1` | `windows-targets 0.53.5` |
| `windows_x86_64_gnullvm` | `0.42.2` | `windows-targets 0.42.2` |
| `windows_x86_64_gnullvm` | `0.52.6` | `windows-targets 0.52.6` |
| `windows_x86_64_gnullvm` | `0.53.1` | `windows-targets 0.53.5` |
| `windows_x86_64_msvc` | `0.42.2` | `windows-targets 0.42.2` |
| `windows_x86_64_msvc` | `0.52.6` | `windows-targets 0.52.6` |
| `windows_x86_64_msvc` | `0.53.1` | `windows-targets 0.53.5` |
| `winnow` | `0.5.40` | `toml_edit 0.20.2` |
| `winnow` | `1.0.5` | `toml 1.2.3+spec-1.1.0`, `toml_edit 0.25.22+spec-1.1.0`, `toml_parser 1.1.7+spec-1.1.0`, `zbus 5.19.3`, `zbus_names 4.3.5`, `zvariant 5.15.3`, `zvariant_utils 4.2.2` |

## Changelog

- 2027-01-01 — `reqwest` 0.13.6 moves to `tower-http` 0.7: that split and its two exceptions are gone. The
  inventory also takes in the updates of `zbus` and `thiserror`.
- 2026-12-22 — Every dependency at its latest release (Tauri 2.13, webkit2gtk 3, tokio 1.55, qrcode 0.15). The
  GTK chain now uses upstream GLib 0.22, so the vendored GLib backport and its verifier are gone, and with them the
  splits of `bitflags`, `heck`, `png`, `proc-macro-crate`, `sha2`, `syn` 1 and `toml_edit` 0.19. One package
  joined the list: `system-deps`, a Linux build dependency (`soup3-sys` uses 7, the GTK crates 9). `nix` held at 0.31.
- 2026-11-11 — Updated rustix to 1.1.6 for its xattr advisory and rechecked the existing duplicate
  exceptions. Regenerated the consumer inventory from Cargo metadata and removed the obsolete shell-plugin hold.

- 2026-10-18 — User approved adding `toml` to the Clippy package list: desktop hardware now shares
  the robot library, joining Figment's existing 0.8.2 and Tauri's existing 1.1.7 in one graph.
  The exact cargo-deny exception was already present; no dependency version or other gate changed.
- 2026-10-17 — `tauri-plugin-shell` held at 2.4.1: 2.5.0 opens a `windows-sys` 0.60/0.61 split.
- 2026-09-06 — Recorded the User-approved, verified duplicate-version exception; all other gates remain blocking.
