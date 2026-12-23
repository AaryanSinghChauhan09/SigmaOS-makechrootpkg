# SigmaOS-makechrootpkg

Clean-chroot package build planner for SigmaOS — generates (or, with
`--execute`, runs) the bind-mount + in-chroot `makepkg` recipe for
reproducible package builds, Arch `makechrootpkg`-style.

- **Category:** Development / Packaging
- **Language:** Rust
- **Provides:** `chroot`, `reproducible`, `build`

## CLI

```
sigmaos-makechrootpkg <chroot> <build-dir> [options]

  --pkg <name>              package to pre-install in chroot (repeatable)
  --mount <src>:<dst>[:ro]  extra bind mount (repeatable)
  --makepkg-arg <arg>       extra makepkg argument (repeatable)
  --source-date-epoch <n>   reproducible-build timestamp
  --script                  emit a runnable shell script instead of a plan
  --execute                 run the generated script (requires root)
```

**Default output is a dry-run plan** — bind mounts, in-chroot commands,
and environment. Nothing is mounted or executed without `--execute`.

## Library

- `ChrootSpec`/`BindMount` models, `validate()`, `mount_plan()`,
  `unmount_plan()`, `build_env()`
- `ChrootError` — fail-fast error enum

## Build & Test

```sh
cargo build
cargo test
cargo clippy -- -D warnings
cargo fmt --check
```

Part of the SigmaOS multi-repository component ecosystem.

## What's next

- Harden edge cases, extend differential tests against the reference behavior, and wire the component into the ISO image / dependent suites.
- Agent entry points: `AGENTS.md` (rules), `STATUS.md` (current state + fleet connections), `COMPONENT.toml` (contract), `wiki/` (full docs).

## See Also

- [SigmaOS-pacman](https://github.com/AaryanSinghChauhan09/SigmaOS-pacman) — package manager
- [SigmaOS-ISO](https://github.com/AaryanSinghChauhan09/SigmaOS-ISO) — bootable images + installers
