# Tests on a Windows PC

GitHub builds and tests every pull request on Windows. The checks here need real launchers and accounts, so somebody runs them by hand on a Windows PC. Nobody has to test after each step. All checks are done once, with the finished version: `installer/test.ps1` leads through them and writes the results into a file next to the program (step 7 of the design). Until then this list collects what the script has to cover, and the work never waits for it.

The full text of the numbered checks is in the Verification Plan of [the design](designs/raswitcher.md).

## What waits

| What to try | Waits since | Needs |
| --- | --- | --- |
| Round corners on Windows 11 and square ones on Windows 10, also after maximize and restore | 2026-12-22 | `raswitcher.exe --demo` from the download `raswitcher-demo`, and the virtual machine |
| Scales of 100%, 150% and 200%, and moving the window between two screens with different scales. Pictures and text stay sharp | 2026-12-22 | the same, and a second screen |
| The icon in the taskbar, in Alt+Tab and in Explorer | 2026-12-22 | the same |
| Every action with the keyboard only. F9 shows the next problem of the design's table and Shift+F9 the one before | 2026-12-22 | the same |
| Narrator reads the name of every button, the accounts with their dates, and the steps of a job | 2026-12-22 | the same |
| Names in Arabic, Chinese and Japanese, and the emoji, which Windows draws with its own fonts | 2026-12-22 | the same |
| Stats page: switches per launcher, most used accounts, no switches, stats off, long, Arabic and emoji names, Clear asking first, and scrolling in the smallest window, with keyboard and Narrator | 2026-12-22 | the same |
| Add launcher page: all 30 launchers with their icons, switches for found launchers, the last shown launcher disabled, Choose program for missing launchers, and scrolling in the smallest window, with keyboard and Narrator | 2026-12-23 | the same |
| Microsoft accounts page (Microsoft Store only): known accounts with Already here or Add, Cancel, Sign in to another account, and long, Arabic and emoji addresses, with keyboard and Narrator | 2026-12-23 | the same |
| Animations turned off in Windows: the dots and bars jump to their new state | 2026-12-22 | the same |
| RAM and CPU time of the open window in Task Manager, as in check 10 | 2026-12-22 | the same |
| Check 8: install and uninstall in a Windows account without administrator rights (no UAC prompt, nothing written outside the user's folders and `HKCU`) | 2026-12-22 | `raswitcher-installer` from the PR's checks, and a standard Windows account |
| Check 8: update while the real `raswitcher.exe` runs (`--quit`, wait up to 3 minutes, relaunch after install; busy message if it does not stop) | 2026-12-22 | the same, once `--quit` is implemented (stand-in tested in `check.ps1`) |
| Check 8: uninstall removes the daily task and Start with Windows entry (`--uninstall`) | 2026-12-22 | the same, once `--uninstall` is implemented (stand-in tested in `check.ps1`) |
| Check 8: clicking a `raswitcher:` link opens the installed app, and Windows shows notifications under the Start menu entry's app ID `Rockeyxx.RASwitcher` | 2026-12-22 | `raswitcher-installer`, once notifications exist |
| An empty value in the real registry comes back empty after a switch, and one that did not exist is gone | 2026-12-22 | The code of step 3 that saves and restores a login |
| The names and pictures from the real files of EA, GeForce NOW, Rockstar, Ubisoft, Battle.net and Discord. The tests use made-up files | 2026-12-22 | the same, and these launchers with an account |

## Results of the numbered checks

| Check | Built in step | Date | Windows | Result |
| --- | --- | --- | --- | --- |
| 1. Steam | 2 | | | |
| 2. Crash | 2, again in 3 and 5 | | | |
| 3. Each launcher | 3 | | | |
| 4. Login warning | 4 | | | |
| 5. Xbox app and Store | 5 | | | |
| 6. Import | 6 | | | |
| 7. Update | 7 | | | |
| 8. Install and uninstall | 4 | | | |
| 9. Window | 2, again in every step that adds a page | 2026-12-22 | 11 | Not complete. With the demo, moving, resizing, snapping and maximizing work. The rest of the check waits in the table above |
| 10. Speed and RAM | 2 | | | |

## What the PC needs

- Windows 11, and Windows 10 version 22H2 in a virtual machine for checks 5 and 9.
- The launchers under test, with two accounts each.
- No build tools. GitHub builds the finished programs when somebody starts the workflow Programs: `gh workflow run programs.yml --ref <branch>`, or on the page Actions. They are on the summary page of that run. `raswitcher` is the normal app and `raswitcher-demo` the one with made-up accounts. GitHub deletes them after 7 days. Both programs are called `raswitcher.exe`, and the demo has to be started with `--demo`.

## Rules

- Write down which account is signed in before a test, and sign it in again afterwards.
- Ask the owner before a test that could sign an account out.
- Do not send keys or mouse clicks from a script while a game runs, because of anti-cheat software.
- Never write names, mail addresses, IDs or tokens into this file or into a log that leaves the PC.

## Launchers and who tested them

| Launcher | Tested by | Date | RASwitcher version |
| --- | --- | --- | --- |
