# Notices

RASwitcher is licensed under the GNU General Public License, version 3 only. The text is in [`LICENSE`](LICENSE).

## TcNo Account Switcher

(c) 2026, TroubleChute (Wesley Pyburn)

<https://github.com/TCNOco/TcNo-Acc-Switcher>, version 4.0.10, GPL-3.0.

The switching logic in `crates/core` is a port of this Go program to Rust, made from December 2026 on. [`port/keep.txt`](port/keep.txt) lists the functions that were ported. The section "Tools for the port" of [the design](docs/designs/raswitcher.md) lists what works differently on purpose. `crates/core/data/Platforms.json` is an unchanged copy.

## steam-go

<https://github.com/Jleagle/steam-go>, commit `76605a554b75`, folder `steamvdf`, MIT license. `crates/core/src/steam/vdf.rs` is a port of it.

## Slint

<https://slint.dev>, version 1.19.1, used under GPL-3.0.

## Libraries

`Cargo.lock` lists all Rust libraries with their versions.

## Names and logos

All launcher names and logos belong to their owners. RASwitcher uses them only to show which launcher is meant.
