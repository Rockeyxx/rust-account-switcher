# Agent notes

RASwitcher switches accounts in game launchers. Version 1 is for Windows, and a Linux version comes after it. The app is a Rust port of [TcNo Account Switcher](https://github.com/TCNOco/TcNo-Acc-Switcher) v4.0.10, with lasting Steam logins and account switching in the Xbox app and the Microsoft Store added.

Status: version 0.1.0 was released on 23 December 2026, and all seven steps of the plan in the design are written. `docs/testing-on-windows.md` lists what still has to be tried on a real Windows PC. The design names ten features for later versions under Future Improvements. The owner decides when they and the Linux version begin.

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
| Xbox app and Microsoft Store | 5 | Done in `crates/core/src/microsoft/`, as two launchers that do not depend on each other. `tests/microsoft.rs` runs them against a made-up PC. Their programs are ended by package and ID (`end_packages`), because helpers such as `RuntimeBroker.exe` outlive the app. "Add account" signs the Xbox app out by itself |
| Installer | 4 | Done. `installer/check.ps1` tests it on GitHub's Windows machine when a file of the installer changes |
| Notification and daily task | 4 | Done: `os/toast.rs`, `os/task.rs`, and `--uninstall` removes the task. The app makes or removes the task at each start with a window, after each job, each reading of the accounts and each change of a setting. The warning and Renew automatically are off by default, so a new user has no task |
| Stats page | 6 | Done |
| Import from TcNo | 6 | Done. `crates/core/tests/import.rs` imports made-up accounts of all 27 recipes from TcNo 4, and the ones that the C# version knew, and switches them. `crates/app/tests/import.rs` does the same on the page |
| Renewing Steam logins, and the daily check | 4 | Done with the stand-in: `steam/renew.rs` and `steam/daily.rs` in `core`, `src/daily.rs` in the app. `tests/daily.rs` runs the check with a made-up Steam, and `tests/daily_window.rs` how the window and the link behave. What needs the real Steam waits in `docs/testing-on-windows.md` |
| The Update button | 7 | Done. `update.rs` finds a newer release, and downloads, checks and starts its installer, and `real.rs` connects it with the window. `tests/update.rs` and `tests/update_button.rs` test it with signed files. `Source::of_this_build` in `update.rs` has the project's two public keys, `crates/app/assets/update.pub` and `update-spare.pub`. The owner made them on 23 December 2026 and keeps the secret halves. A build with the feature `demo` takes the keys of the tests instead. `programs.yml` checks that a normal program has both real keys, and neither the key nor the variables of the tests |
| Pictures of the accounts | 3 | Done, also the copies of the pictures that GOG Galaxy and Origin keep on the PC. `worker.rs` of the app has the thread that loads them |
| Release files | 7 | `release.yml` builds a draft release from a version tag, and `installer/sign.sh` signs its installer on the owner's PC. `installer/scripts-test.sh` tests the scripts. Both made version 0.1.0 without a change. For the next release, raise the version in `Cargo.toml` and `Cargo.lock` first, because `installer/check-release.sh` compares it with the tag |
| The menu of an account | 7 | Done with the stand-in: a right-click offers a switch with a status, in offline mode or with an installed game. See `steam/local_config.rs` and `steam/library.rs` in `core`, `src/menu.rs` and `ui/menu.slint` in the app. What needs the real Steam waits in `docs/testing-on-windows.md` |
| The script for the final tests | 7 | Done: `installer/test.ps1` with its list `installer/TESTS.md`. `test.ps1 -List` prints the steps for the list. `installer/test.Tests.ps1` does all steps of part 1 on a made-up PC, and GitHub runs it in Windows PowerShell 5.1. The Rust tests write the log samples in `installer/test-logs/`. `programs.yml` builds the download `RASwitcher-test`. On 23 December 2026 the Windows PC was tested twice, and no login was lost. `docs/testing-on-windows.md` has the results and what still waits |

- `docs/designs/raswitcher.md` is the design. Read it before you build anything. `docs/designs/mockup.html` shows the screens, and `docs/feasibility.md` holds the measurements.
- `port/README.md` tells how to port a function and compare it with TcNo. Read it before you port anything. `port/keep.txt` lists the functions to port, and `port/stubs.txt` the ones that get a stand-in.
- The work happens on a Linux PC. The Windows PC is only for tests, and it is not always on. Do not wait for it. Write down what has to be tried there and go on with the next part.
- Code that compiles on any system comes first. Only `crates/core/src/os/windows/` and `crates/app/src/os/` may need Windows.
- Run TcNo's code and Wine only in `port/sandbox.sh`, which has no home folder and no internet. TcNo deletes and replaces login files, and Wine changes the file types of the desktop.
- This repository is public with its whole history. Keep account names, emails, Steam IDs, tokens and home folder paths out of files, tests, recordings, commit messages and pull requests.
- The switching logic comes from a GPL-3.0 project, so this project is GPL-3.0 as well. Keep TcNo's copyright notices. Do not reuse its name or logo.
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
installer/scripts-test.sh   # after a change to a script in installer/, needs git, jq and minisign
RASWITCHER_WRITE_SAMPLES=1 cargo test --package raswitcher-core --all-features --test steam --test microsoft the_script_of   # after a change to the lines of the log
cargo run --all-features -- --demo
cargo run --all-features --example picture -- window.png 2   # draws the window without a screen
# the pictures of the README, after a change of the look
cargo run --all-features --example picture -- docs/images/accounts.png 2 mockup
cargo run --all-features --example picture -- docs/images/switch.png 2 mockup pick:night switch wait:1.2
cargo run --all-features --example picture -- docs/images/settings.png 2 mockup page:settings
```

On a Linux PC with Wine, a Windows program may start through Wine by itself. `cargo test` and `cargo run` for the Windows target are safe, because `.cargo/config.toml` sends them through `port/sandbox.sh`. Never start a built `.exe` directly.

- Versions of all libraries stand in the root `Cargo.toml`, and the design lists which ones to use. Add a library together with the first code that needs it, because Cargo warns about unused ones.
- Test everything here first, push once per pull request, and start the workflow Programs (`gh workflow run programs.yml`) only at the end of a step or after a change to the release build. Pull requests do not check the release build.
- `main` is protected on GitHub: changes come in only through pull requests, and only as a squash. The title is a short conventional message, such as `feat(core): read the shortcuts of the start menu`. `CONTRIBUTING.md` has the rules for everybody.
- A published release can never be changed, because immutable releases are on. `release.yml` makes a draft, and everything has to be in it before the owner publishes it.

EGM artifact directory: .egm
