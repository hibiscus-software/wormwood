# 0001 — Development environment

Recorded at stage 01 (2026-12-20).

| Item      | Value                                                  |
| --------- | ------------------------------------------------------ |
| OS        | Windows 11 IoT Enterprise LTSC 2024 (10.0.26100.10251) |
| GPU       | NVIDIA GeForce RTX 5070                                |
| Driver    | 610.88                                                 |
| Toolchain | rustc 1.100.1, cargo 1.100.1 (stable, x86_64-pc-windows-msvc) |
| Linker    | rust-lld (bundled with rustup), see `.cargo/config.toml` |
| Git LFS   | 3.6.0                                                  |

## Resolved crate versions

| Crate     | Version | Why                                                   |
| --------- | ------- | ----------------------------------------------------- |
| `bevy`    | 0.20.1  | Latest 0.20.x on crates.io. MSRV 1.97.1, toolchain is newer. |
| `avian3d` | 0.8.0   | Avian README version table: Bevy 0.20 ↔ Avian 0.8. Depends on `bevy ^0.20`. Published release, no git branch. |

No toolchain update was needed.
