# SigmaOS-man-db

Manual-page database for SigmaOS — indexes man pages, renders them,
and provides `whatis`/`apropos`-style search. Ships four binaries.

- **Category:** Base / POSIX tools
- **Language:** Rust

## Binaries

| Binary | Purpose |
|---|---|
| `sigmaos-man <name>[.<section>]` | show a manual page |
| `sigmaos-mandb [--dir DIR]...` | rebuild the index (default: system manpath) |
| `sigmaos-whatis <name>` | one-line description |
| `sigmaos-apropos <keyword>` | search descriptions |

## Model

`lib.rs` parses man pages into `ManPage`, `build_index(roots)` produces
a `BTreeMap<String, ManPage>` over `default_roots()`, `lookup()`
prefers exact name match then any section, `search()` backs
whatis/apropos, and `render()` formats output. The index persists at
`$SIGMAOS_MAN_DB` or `~/.cache/sigmaos/man.db`.

## Build & Test

```sh
cargo build
cargo test
cargo clippy -- -D warnings
cargo fmt --check
```

Part of the SigmaOS multi-repository component ecosystem.

## See Also

- [SigmaOS](https://github.com/AaryanSinghChauhan09/SigmaOS) — fleet connector & registry
- [SigmaOS-coreutils](https://github.com/AaryanSinghChauhan09/SigmaOS-coreutils) — core text/file tools
- [SigmaOS-ISO](https://github.com/AaryanSinghChauhan09/SigmaOS-ISO) — bootable images + installers
