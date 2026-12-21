# SigmaOS-makechrootpkg

Clean-chroot package builder: chroot spec, bind-mount plan, makepkg execution plan, cleanup — inspired by chroot build isolation

## Overview

`SigmaOS-makechrootpkg` — Clean-chroot package builder: chroot spec, bind-mount plan, makepkg execution plan, cleanup — inspired by chroot build isolation. It follows the fleet-wide
engineering principles: single responsibility, fail-fast errors, secure
defaults, AAA-tested code, and SigmaOS identity only.

## Component Contract

See `COMPONENT.toml` for the machine-readable contract (`provides`,
`depends_on`, maturity). See `AGENTS.md` for agent/contributor rules.

## See Also

- [SigmaOS](https://github.com/AaryanSinghChauhan09/SigmaOS) — fleet connector and registry
