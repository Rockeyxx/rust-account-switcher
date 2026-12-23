# Agent notes

RASwitcher switches accounts in game launchers. Version 1 is for Windows, and a Linux version comes after it. The app will be a Rust port of [TcNo Account Switcher](https://github.com/TCNOco/TcNo-Acc-Switcher) v4.0.10, with lasting Steam logins and account switching in the Xbox app and the Microsoft Store added.

Status: step 1 of the plan in the design, "Code for any system", is done. Steps 2 to 6 are in work at the same time, and step 7, the first release, follows.

| Part of step 1 | State |
| --- | --- |
| Repository files and CI | Done |
| Tools for the port, and `paths.rs` as the first unit | Done. `port/record.py <Rust file>` records a unit |
| The window with made-up accounts, `--demo` | Done. `tests/window.rs` does every action by mouse and by keyboard. What needs a Windows PC waits in `docs/testing-on-windows.md` |
| Interfaces: `error.rs`, `launcher.rs`, `os/mod.rs`, and the stand-in `os/fake.rs` | Done |
| The switch, its note, and the saved data | Done. The top of `launcher.rs` has the rules for a launcher, and `tests/switch/made_up.rs` is an example of one |
| The other base files of `core` | Done: `fsutil.rs`, `safe_delete.rs`, `registry.rs` and `lnk.rs` |
| Steam | Done with the stand-in: the list, switching, adding, removing and the days left. See `crates/core/src/steam/`. What needs the real Steam waits in `docs/testing-on-windows.md` |
| The 27 recipes | Done. `recipe/mod.rs` is the launcher of a recipe. `tests/recipes.rs` switches all 27 with made-up files and needs `--all-features`. Real launchers wait in `docs/testing-on-windows.md` |
| TcNo's functions for the import | Done: finding TcNo's folder, its account lists, and older Riot logins |

Parts of steps 2 to 6:

| Part | Step | State |
| --- | --- | --- |
| The Windows layer, `os/windows/` | 2 and 3 | Done. `tests/windows_layer.rs` closes, starts and switches a dummy launcher with real files and a real registry key. To run only some of these tests, first build it with `cargo build --example dummy_launcher`. What needs a Windows PC waits in `docs/testing-on-windows.md` |
| The window with the real accounts | 2, 3 and 5 | Done. `real.rs` is the real `Backend`, and `app.rs` says what each start option does. `system()` and `launchers()` in `crates/app/src/os/mod.rs` give the window the Windows layer and all 30 launchers. `tests/launchers.rs` checks them on a made-up PC. `tests/program.rs` runs the finished program with made-up launchers: first start, a switch, the app ended in the middle of one, a second copy, `--quit` and `--uninstall`. It runs only in the sandbox and on GitHub, and it stops on a PC with real launchers or RASwitcher |
| Icons of all launchers | 3 | Done. `tests/launcher_icons.rs` checks that each launcher has one |
| Add launcher page | 3 | Done |
| Microsoft accounts page | 5 | Done, also with the accounts that Windows knows |
| Xbox app and Microsoft Store | 5 | Done in `crates/core/src/microsoft/`, as two launchers that do not depend on each other. `tests/microsoft.rs` runs them against a made-up PC |
| Installer | 4 | Done. `installer/check.ps1` tests it on GitHub's Windows machine when a file of the installer changes |
| Notification and daily task | 4 | Done: `os/toast.rs`, `os/task.rs`, and `--uninstall` removes the task. No code of the app shows the notification or creates the task yet. That comes with the daily check |
| Stats page | 6 | Done |
| Import from TcNo | 6 | The page is done, with made-up accounts. Copying the accounts is in work |
| Renewing Steam logins, and the daily check | 4 | In work |
| The Update button | 7 | In work |
| Pictures from the internet | 3 | In work |

- `docs/designs/raswitcher.md` is the design. Read it before you build anything. `docs/designs/mockup.html` shows the screens, and `docs/feasibility.md` holds the measurements.
- `port/README.md` tells how to port a function and compare it with TcNo. Read it before you port anything. `port/keep.txt` lists the functions to port, and `port/stubs.txt` the ones that get a stand-in.
- The work happens on a Linux PC. The Windows PC is only for tests, and it is not always on. Do not wait for it. Write down what has to be tried there and go on with the next part.
- Code that compiles on any system comes first. Only `crates/core/src/os/windows/` and `crates/app/src/os/` may need Windows.
- Run TcNo's code and Wine only in `port/sandbox.sh`, which has no home folder and no internet. TcNo deletes and replaces login files, and Wine changes the file types of the desktop.
- This repository will become public. Keep account names, emails, Steam IDs, tokens and home folder paths out of files, tests, recordings, commit messages and pull requests.
- The code will come from a GPL-3.0 project, so this project is GPL-3.0 as well. Keep TcNo's copyright notices. Do not reuse its name or logo.
- `reference/tcno` is an ignored clone of TcNo at tag `v4.0.10`. Clone it if it is missing. Read it, and never edit or commit it.
- Product and design decisions belong to the owner. Show options and let them choose.

## Commands

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo clippy --workspace --all-targets --all-features --locked --target x86_64-pc-windows-gnu -- -D warnings
cargo test --workspace --all-features --locked
cargo test --workspace --all-features --locked --target x86_64-pc-windows-gnu
# the whole program, in the sandbox
cargo build --package raswitcher-core --example dummy_launcher --locked --target x86_64-pc-windows-gnu
cargo test --package raswitcher --test program --locked --target x86_64-pc-windows-gnu -- --ignored
cargo deny check
cargo run --all-features -- --demo
cargo run --all-features --example picture -- window.png 2   # draws the window without a screen
```

On a Linux PC with Wine, a Windows program may start through Wine by itself. `cargo test` and `cargo run` for the Windows target are safe, because `.cargo/config.toml` sends them through `port/sandbox.sh`. Never start a built `.exe` directly.

- Versions of all libraries stand in the root `Cargo.toml`, and the design lists which ones to use. Add a library together with the first code that needs it, because Cargo warns about unused ones.
- GitHub gives a private repository a small amount of free machine time per month, and Windows costs the most. So test everything here first, push once per pull request, and start the workflow Programs (`gh workflow run programs.yml`) only at the end of a step or after a change to the release build. Pull requests do not check the release build.
- Pull requests are squashed. The title is a short conventional message, such as `feat(core): read the shortcuts of the start menu`.

EGM artifact directory: .egm
