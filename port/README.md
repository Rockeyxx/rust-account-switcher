# Porting TcNo's code

The app is a Rust port of [TcNo Account Switcher](https://github.com/TCNOco/TcNo-Acc-Switcher) v4.0.10, which is written in Go. The tools in this folder record what a Go function returns, and a Rust test compares the Rust function with that recording. Nothing here is part of the app.

## What you need

- A Linux PC with Go 1.27, Wine 11, bubblewrap, Python 3, rustup and [rust-anything](https://github.com/erkamyaman/rust-anything) 6.3.0 (`cargo install rust-anything --version 6.3.0`).
- TcNo's code in the main checkout. All worktrees use the same copy:

```bash
git clone --branch v4.0.10 --depth 1 https://github.com/TCNOco/TcNo-Acc-Switcher reference/tcno
(cd reference/tcno && go mod download)
```

## The sandbox

`sandbox.sh` runs a command without the home folder and without the internet. TcNo's code deletes and replaces login files, and Wine changes the file types of the desktop, so both run only in there.

`cargo test --target x86_64-pc-windows-gnu` uses the sandbox by itself, because `.cargo/config.toml` names it as the runner. If a tool of the sandbox is missing, the test program does not start.

Everything the sandbox writes goes to a work folder outside the repository. `work-folder.sh` prints it. Each branch has its own, so several worktrees can record at the same time. The first run in a new work folder takes about 30 seconds longer, because it sets up Wine.

## Port one Rust file

`keep.txt` names the Go functions for each Rust file. The example is `paths.rs`.

1. Give each private function a public door in `doors/<Go package>/doors.go`, because rust-anything calls only public ones. The door of `windowsReservedFileStem` is called `PortWindowsReservedFileStem`.
2. Write realistic inputs into `inputs/paths.jsonl`, one call per line. The generated inputs are too weak alone. In a trial, a wrong port passed 422 of them. Use made-up names and `example.com`.
3. Record on Linux and on Windows at the same time. This takes about 10 seconds. The result is `paths.linux.jsonl` and `paths.windows.jsonl` in `crates/core/tests/cases/`.

   ```bash
   port/record.py paths.rs internal/paths
   ```

4. Write the Rust functions. Then add `crates/core/tests/port_cases/paths.rs`, which says which Rust function stands for which Go function, and add the unit to `units!` in `crates/core/tests/port_cases.rs`.
5. Compare on both systems. All cases have to match. A call without a Rust function fails the test too.

   ```bash
   cargo test --package raswitcher-core --test port_cases
   cargo test --package raswitcher-core --test port_cases --target x86_64-pc-windows-gnu
   ```

6. Break the Rust function in a few places and see that cases fail. If none does, add inputs.

`--count 2000` generates ten times as many inputs. Use it to look for differences, and do not commit that recording.

## Rules for the comparison

- Do not loosen it to make a case pass. There is one exception: the text of an error that comes from Windows itself, because Wine uses other words. Compare the number of the error there, and name the function here.
- A function that returns nothing cannot be compared. Give it a door that returns what it has changed.
- All calls run in one program, and TcNo remembers many first results. A door has to reset them, for example with `ResetForTest` in `internal/paths`.

## Intended differences

A direct port comes first and must show no difference. Then the changes from the table "Intended differences to Go" in [the design](../docs/designs/raswitcher.md) are made. New tests replace the recorded cases that no longer fit, and this table names them.

| Rust file | What is different | Cases that were replaced |
| --- | --- | --- |

## Decisions

- `unicode-properties` stays at exactly version 0.1.4. It has the Unicode 17 tables of Go 1.27. The import has to find TcNo's folders by the same names, and with other tables some letters would become underscores. All 1,112,064 characters were compared.
