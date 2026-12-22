# Tests on a Windows PC

GitHub builds and tests every pull request on Windows. The checks here need real launchers and accounts, so somebody runs them by hand on a Windows PC. That PC is not always on. A check waits here until it is, and the work goes on in the meantime.

The full text of the numbered checks is in the Verification Plan of [the design](designs/raswitcher.md).

## What waits

| What to try | Waits since | Needs |
| --- | --- | --- |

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
| 9. Window | 2, again in every step that adds a page | | | |
| 10. Speed and RAM | 2 | | | |

## What the PC needs

- Windows 11, and Windows 10 version 22H2 in a virtual machine for checks 5 and 9.
- The launchers under test, with two accounts each.
- No build tools. Every pull request has the finished programs: open its page, then Checks, CI and Summary. `raswitcher` is the normal app and `raswitcher-demo` the one with made-up accounts. GitHub deletes them after 7 days.

## Rules

- Write down which account is signed in before a test, and sign it in again afterwards.
- Ask the owner before a test that could sign an account out.
- Do not send keys or mouse clicks from a script while a game runs, because of anti-cheat software.
- Never write names, mail addresses, IDs or tokens into this file or into a log that leaves the PC.

## Launchers and who tested them

| Launcher | Tested by | Date | RASwitcher version |
| --- | --- | --- | --- |
