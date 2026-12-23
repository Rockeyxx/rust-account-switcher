# Notices

RASwitcher is licensed under the GNU General Public License, version 3 only. The text is in [`LICENSE`](LICENSE).

## TcNo Account Switcher

(c) 2026, TroubleChute (Wesley Pyburn)

<https://github.com/TCNOco/TcNo-Acc-Switcher>, version 4.0.10, GPL-3.0.

The switching logic in `crates/core` is a port of this Go program to Rust, made from December 2026 on. [`port/keep.txt`](port/keep.txt) lists the functions that were ported. The section "Tools for the port" of [the design](docs/designs/raswitcher.md) lists what works differently on purpose. `crates/core/data/Platforms.json` is an unchanged copy. `crates/core/tests/files/tcno/question-mark.webp`, only for a test, is its picture `QuestionMark.webp`.

## steam-go

<https://github.com/Jleagle/steam-go>, commit `76605a554b75`, folder `steamvdf`, MIT license. `crates/core/src/steam/vdf.rs` is a port of it.

## Slint

<https://slint.dev>, version 1.19.1, used under GPL-3.0.

## Fonts

Both fonts are under the SIL Open Font License 1.1. [`cut.py`](crates/app/assets/fonts/cut.py) downloads them at the commits below and cuts them to the weights of the window: `python3 crates/app/assets/fonts/cut.py <folder for the downloads>`.

- Archivo, (c) 2020 The Archivo Project Authors, <https://github.com/Omnibus-Type/Archivo>, commit `211127690e8f`, weights 450, 550, 600 and 640. Its digits of equal width became the normal ones. License: [`Archivo-OFL.txt`](crates/app/assets/fonts/Archivo-OFL.txt).
- Doto, (c) 2024 The Doto Project Authors, <https://github.com/oliverlalan/Doto>, commit `1c587f2eed62`, weight 900, without its full stop. License: [`Doto-OFL.txt`](crates/app/assets/fonts/Doto-OFL.txt).

## Icons

The icons of Steam, Epic Games, Riot Games, Xbox and Microsoft Store in `crates/app/assets/launchers` come from [Simple Icons](https://simpleicons.org), version 16.41.0, and version 11 for Xbox (CC0). The other 24 come from TcNo Account Switcher (GPL-3.0). The pictures of the made-up accounts in `crates/app/assets/demo` were drawn for this project.

## Libraries

`Cargo.lock` lists all Rust libraries with their versions.

## Names and logos

All launcher names and logos belong to their owners. RASwitcher uses them only to show which launcher is meant.
