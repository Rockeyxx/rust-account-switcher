# Feasibility: a Windows account switcher with Xbox and lasting Steam logins

Checked on 2026-12-21 and 2026-12-22. The app is feasible. Xbox is the one part that needs a test on Windows before it is built, because no published tool shows a working method.

| Goal | Verdict | Still unproven |
| --- | --- | --- |
| Steam logins that last | Yes | Nothing. Steam on Windows gave the same numbers as on Linux |
| Fast switching | Partly | Steam's own restart takes most of the time |
| Official Xbox app with Game Pass | Likely | Whether its saved sign-in can be swapped |
| Epic, Riot, Battle.net and others | Yes | Nothing. TcNo and accshift already switch these |

## Why Steam logins die

Steam keeps one login token per account in `local.vdf`. At every logon it writes the token's issue and expiry dates to `logs/connection_log.txt`. The numbers here come from those lines on two PCs. The Linux PC has two Steam installs and logs from January to December 2026. The Windows 11 PC has logs from May to December 2026. No token was decrypted.

- A login made with "Remember me" lasts about 211 days (59 tokens on Linux and 4 on Windows, 210 to 212 days).
- A login made without it lasts 30 days (2 tokens on Linux).
- Steam renews a login by itself, but only when the account is opened in roughly the last 60 days before expiry.

| Days left when the account was opened | PC | Renewed by Steam |
| --- | --- | --- |
| 88.4, 84.4 | Windows | No |
| 69.3, 68.8, 68.7, 67.2, 66.4, 64.0, 62.6, 61.1, 60.3 | Linux | No |
| 59.3 | Windows | Yes, new expiry 211 days after that logon |
| 59.0 | Linux | Yes, new expiry 211 days after that logon |
| 47.1 | Linux | Yes, new expiry 211 days after that logon |

An account opened with 61 days left and then ignored for two months is signed out. The Linux PC shows a real case. One login expired after 212 days without a renewal. When the account was opened 81 days later, Steam refused it with `License expired`. Steam still lists that account as remembered, but its token is gone.

The Windows PC shows a second one. An account was signed in on 24 May 2026 and not opened again until 21 December, 7 minutes before its login was due to end. Steam refused it with `Access Denied`. The log does not say why. On the Linux PC that answer only came for logins that were 0 to 5 days old, long before their end, so Steam can also cancel a login early. The app has to treat both answers as "sign in again".

Three renewals on two PCs are too few to call the 60-day limit certain, and Valve does not publish the window ([server PR 654][pr654]).

A renewal takes seconds. Steam's `logs/configstore_log.txt` records every time it saves `local.vdf`. In the three renewals that save came 1, 1 and 4 seconds after the logon. On the Linux PC, Steam saved the file within a minute of only 6 of the 439 repeat logons with more than 60 days left. One normal start of Steam should therefore be enough to renew a login, and the log shows when the new token is on disk.

## What current switchers do

TcNo v4.0.10 edits `loginusers.vdf` and two registry values, then restarts Steam ([`switcher.go`][tcno-switch]). Its source never mentions `local.vdf`, so it cannot see that a login is about to expire. Its author's answer to a similar report is that staying signed in is up to Steam ([issue 196][tcno196]). It also does not check whether the sign-in worked. It reports the switch as done once it has asked Windows to start Steam.

TcNo also writes `RememberPassword` = 0 for every account except the target. The effect on the other logins is unknown and should be tested on Windows.

## Keeping logins alive

1. Read each account's expiry date and show it in the app.
2. When an account has less than 60 days left, start Steam once as that account, wait until `local.vdf` is saved, then go back to the account that was signed in before. This is about two extra logons per account per year.
3. Later, renew in the background without opening Steam. Valve's protocol has a call for it, `GenerateAccessTokenForApp` with renewal allowed ([protocol file][proto]). `swch` already logs on from Rust with the cached token and makes this call with renewal turned off ([`native_steam.rs`][swch]). `SteamDock` writes tokens back into `local.vdf` ([`connect-cache.ts`][steamdock]). None of the six switchers checked combines the two.
4. Never restore an older copy of a token over a newer one. After a renewal the old token stops working ([steam-user documentation][steamuser]).

A password change or "deauthorize all devices" still ends a login. No switcher can prevent that.

## Speed

On the Windows PC, Steam needs a median of 9 seconds from process start to logged on (74 starts) and closes in 1 second (6 times). On the Linux PC it needs 10 seconds in the native install (15 starts) and 22 seconds in the Flatpak install (304 starts), and closes in 2 to 3 seconds. Every switcher that restarts Steam pays this cost. The app can only remove its own delays, such as loading the account list and waiting for Steam to exit.

How the app closes Steam also matters. According to a comment in TcNo's Windows code, Steam reacts to a normal window-close message by minimizing to the tray. A switcher that relies on that message waits until its time limit on every switch and then has to kill Steam. TcNo v4.0.10 runs `steam.exe -shutdown` instead ([`native_quit_windows.go`][tcno-quit]), and this app should do the same.

The slowness reported for TcNo was a window that froze for about 15 seconds with 30 accounts ([issue 263][tcno263]). The author closed that report in November 2026 because the rewrite in Go should fix it. The new version has not been timed here.

## Xbox app

- The official switch is Sign out, Sign in, Switch accounts, then pick an account already linked to the PC ([Windows Report][winreport]).
- Game Pass follows the Microsoft Store account, which is a separate setting inside the Xbox app ([Microsoft Q&A][qa-store]). Microsoft's developer documentation says that 10 to 15% of Xbox users on Windows have a different account in the Store ([GDK documentation][gdk-mismatch]). A full switch has to change both.
- The sign-in is shared with Windows, the Store and Game Bar. Users report the app signing itself back in to the old account ([Microsoft Q&A][qa-loop]).

Microsoft's support answers place the saved sign-in in Credential Manager entries that start with `Xbl` and in the `TokenBroker` folder of the Xbox Identity Provider ([Microsoft Q&A][qa-creds]). That is out of date for the current app. The Windows PC checked here had the app open and signed in (version 2701.1001.48.0, Gaming Services 39.120.8001.0). It had no `Xbl` entries, and that folder had not changed for 210 days. These places were in use instead:

| Place | What it holds |
| --- | --- |
| Registry key `HKCU\Software\Microsoft\XboxLive` | The current Xbox user: account ID, Xbox ID and gamertag |
| `LocalState\Auth` in the Gaming Services package folder | Xbox tokens, encrypted for the Windows user ([Xbox-Achievement-Unlocker][xau]). That user can change the files without administrator rights |
| Windows' own account stores | The Microsoft accounts on the PC. It had four at the same time, and the Xbox app used a different one than Windows itself |

There are two possible methods:

1. Save and restore the registry key and the token folder for each account. The Microsoft accounts themselves stay signed in to Windows, so they may not need to be copied. TcNo already does a similar swap for Epic (a Credential Manager entry) and for WhatsApp and Spotify (Microsoft Store apps) ([`Platforms.json`][tcno-platforms]).
2. If the app rejects that, automate the official Switch accounts menu. It is slower but uses the supported path.

GitHub searches for an Xbox account switcher returned no repositories.

## How to build it

The owner chose to port [TcNo][tcno] v4.0.10 to Rust with [rust-anything][rustany] first, and then add the Xbox and login features. New code would have to relearn what TcNo already knows about each launcher. Its Epic switch is one example. It swaps a Windows credential together with Epic's login files, puts the old state back if a step fails, and keeps encrypted recovery copies ([`epic_new_launcher.go`][tcno-epic]). The Xbox app needs the same kind of swap.

TcNo is licensed under GPL-3.0, so a published port has to use GPL-3.0 too.

TcNo v4.0.10 has about 108,000 lines of Go and 55,000 lines of tests. rust-anything 6.3.0 was tried on it:

| Question | Result |
| --- | --- |
| Can it plan the whole app? | Yes. It found 86,957 lines in 98 units and none is blocked. On Linux it must run with `GOOS=windows`, or it leaves out the Windows code without a warning |
| How much of the port can it compare with the original? | 308 of 651 public functions. The code that switches accounts is only partly covered: 31 of 58 in `internal/steam`, and 6 of 27 in `internal/basic`, which handles the other launchers |
| Are its generated test inputs enough? | No. In a small trial unit, a wrong port whose `unescape` function did nothing matched all 422 generated cases and passed the final check. After 19 realistic strings were added, it failed 23 of 460 cases. A correct port passed all 460 |

The port therefore needs three rules:

1. Every unit gets inputs from TcNo's own tests or from real launcher files with the personal data removed.
2. Windows-only functions are recorded on a Windows PC.
3. Closing a launcher, writing the registry and swapping credentials cannot be checked by comparing return values. They are tested with the real launchers.

Three other projects are useful for comparison:

| Project | License | Use |
| --- | --- | --- |
| [accshift][accshift] | MIT | Rust switcher for Steam, Riot, Battle.net, Epic, Ubisoft and Roblox. It does not read `local.vdf` and has no Xbox support |
| [steamroom][steamroom], [steam-vent][steamvent] | MIT or Apache-2.0, MIT | Rust clients for Steam's network, needed only for background renewal |

## Next tests on Windows

1. Switch between two accounts in the Xbox app by hand and record what changes in the places above. Then try to put the first account back.
2. Switch once with TcNo v4.0.10, then check whether the other accounts still have their tokens in `local.vdf`. An older TcNo is installed on the PC checked here, and all three accounts in Steam's list still have theirs.

[accshift]: https://github.com/klNuno/accshift
[gdk-mismatch]: https://learn.microsoft.com/en-us/gaming/gdk/docs/store/commerce/pc-specific-considerations/xstore-handling-mismatched-store-accounts
[pr654]: https://github.com/stardew-valley-dedicated-server/server/pull/654
[proto]: https://github.com/SteamTracking/Protobufs/blob/master/steam/steammessages_auth.steamclient.proto
[qa-creds]: https://learn.microsoft.com/en-us/answers/questions/5706900/i-cant-switch-emails-on-the-xbox-app
[qa-loop]: https://learn.microsoft.com/en-us/answers/questions/6025292/xbox-account-sign-out-and-sign-in-issue
[qa-store]: https://learn.microsoft.com/en-us/answers/questions/1528596/i-bought-the-game-pass-ultimate-subscription-and-m
[rustany]: https://github.com/erkamyaman/rust-anything
[steamdock]: https://github.com/Belagum/SteamDock/blob/main/src/main/steam/connect-cache.ts
[steamroom]: https://github.com/landaire/steamroom
[steamuser]: https://github.com/DoctorMcKay/node-steam-user#renewrefreshtokens
[steamvent]: https://codeberg.org/steam-vent/steam-vent
[swch]: https://github.com/Kabarab/swch/blob/main/src/auto_claim/native_steam.rs
[tcno]: https://github.com/TCNOco/TcNo-Acc-Switcher
[tcno-epic]: https://github.com/TCNOco/TcNo-Acc-Switcher/blob/v4.0.10/internal/basic/epic_new_launcher.go
[tcno-platforms]: https://github.com/TCNOco/TcNo-Acc-Switcher/blob/v4.0.10/Platforms.json
[tcno-quit]: https://github.com/TCNOco/TcNo-Acc-Switcher/blob/v4.0.10/internal/steam/native_quit_windows.go
[tcno-switch]: https://github.com/TCNOco/TcNo-Acc-Switcher/blob/v4.0.10/internal/steam/switcher.go
[tcno196]: https://github.com/TCNOco/TcNo-Acc-Switcher/issues/196
[tcno263]: https://github.com/TCNOco/TcNo-Acc-Switcher/issues/263
[winreport]: https://windowsreport.com/switch-accounts-xbox-app-windows-11/
[xau]: https://github.com/Fumo-Unlockers/Xbox-Achievement-Unlocker/pull/545
