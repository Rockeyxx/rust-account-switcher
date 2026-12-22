# Agent notes

RASwitcher switches accounts in game launchers. Version 1 is for Windows, and a Linux version comes after it. The app will be a Rust port of [TcNo Account Switcher](https://github.com/TCNOco/TcNo-Acc-Switcher) v4.0.10, with lasting Steam logins and account switching in the Xbox app and the Microsoft Store added.

Status: the design is approved, and there is no product code yet. The next task is step 1 of the plan in the design.

- `docs/designs/raswitcher.md` is the design. Read it before you build anything. `docs/designs/mockup.html` shows the screens, and `docs/feasibility.md` holds the measurements.
- `port/keep.txt` lists the functions of TcNo to port, and `port/stubs.txt` the ones that get a stand-in.
- The work happens on a Linux PC. The Windows PC is only for tests, and it is not always on. Do not wait for it. Write down what has to be tried there and go on with the next part.
- Code that compiles on any system comes first. Only `crates/core/src/os/windows/` and `crates/app/src/os/` may need Windows.
- Run TcNo's code and Wine only in a sandbox without the home folder. TcNo deletes and replaces login files, and Wine changes the file types of the desktop.
- This repository will become public. Keep account names, emails, Steam IDs, tokens and home folder paths out of files, tests, recordings, commit messages and pull requests.
- The code will come from a GPL-3.0 project, so this project is GPL-3.0 as well. Keep TcNo's copyright notices. Do not reuse its name or logo.
- `reference/tcno` is an ignored clone of TcNo at tag `v4.0.10`. Clone it if it is missing. Read it, and never edit or commit it.
- Product and design decisions belong to the owner. Show options and let them choose.

EGM artifact directory: .egm
