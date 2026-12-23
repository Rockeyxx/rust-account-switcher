# Feasibility: a Windows account switcher with Xbox and lasting Steam logins

Checked on 2026-12-21 and 2026-12-22. The app is feasible. The Xbox switch, which no published tool offers, and the Microsoft Store switch were both tried on a Windows 11 PC and work. The app that follows from these results is described in [its design](designs/raswitcher.md).

| Goal | Verdict | Still unproven |
| --- | --- | --- |
| Steam logins that last | Yes. Steam on Windows gave the same numbers as on Linux | Whether Steam also renews a login while the screen is locked |
| Fast switching | Partly | Steam's own restart takes most of the time |
| Official Xbox app | Yes, in about 7 seconds | What a switch does to a running game or installation |
| Microsoft Store account, which holds Game Pass | Yes, in about 3 seconds, or 11 when the Xbox app restarts too | What a switch does to a running game or installation |
| Epic, Riot, Battle.net and others | Yes | Nothing. TcNo and accshift already switch these |
| Little RAM and CPU use | Yes | The numbers on Windows. The window was measured on Linux only |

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

The new expiry date appears in the log only at the next logon of that account. The issue date does not help to calculate it. In both renewals on the Linux PC the new token kept the issue date of the old one.

## What current switchers do

TcNo v4.0.10 edits `loginusers.vdf` and two registry values, then restarts Steam ([`switcher.go`][tcno-switch]). Its source never mentions `local.vdf`, so it cannot see that a login is about to expire. Its author's answer to a similar report is that staying signed in is up to Steam ([issue 196][tcno196]). It also does not check whether the sign-in worked. It reports the switch as done once it has asked Windows to start Steam.

TcNo also writes `RememberPassword` = 0 for every account except the target. Steam itself does not do that. In the Flatpak install on the Linux PC, both accounts have the value 1. The effect on the other logins is unknown, so the new app should leave those values alone.

## Keeping logins alive

1. Read each account's expiry date and show it in the app.
2. When an account has less than 60 days left, start Steam as that account and wait until `local.vdf` is saved. Start it once more, because only then does the log show the new expiry date. Then go back to the account that was signed in before. Each account needs this about twice a year.
3. Never restore an older copy of a token over a newer one. After a renewal the old token stops working ([steam-user documentation][steamuser]).

The app does not renew a login without opening Steam. Valve's protocol has a call for that, `GenerateAccessTokenForApp` with renewal allowed ([protocol file][proto]), and `swch` already makes this call from Rust with renewal turned off ([`native_steam.rs`][swch]). There are three reasons against it:

- For a login made by the Steam client, Steam accepts the call only over a logged-on connection to its network ([steam-session source][steamsession]). The app would have to decrypt the login and act as a Steam client.
- [Steam's agreement][ssa] forbids emulating Valve's communication protocols (section 2.G).
- The old token stops working at once. If the connection or the PC fails before the new one is saved, the login is lost.

A password change or "deauthorize all devices" still ends a login. No switcher can prevent that.

## Speed

On the Windows PC, Steam needs a median of 9 seconds from process start to logged on (74 starts) and closes in 1 second (6 times). On the Linux PC it needs 10 seconds in the native install (15 starts) and 22 seconds in the Flatpak install (304 starts), and closes in 2 to 3 seconds. Every switcher that restarts Steam pays this cost. The app can only remove its own delays, such as loading the account list and waiting for Steam to exit.

How the app closes Steam also matters. According to a comment in TcNo's Windows code, Steam reacts to a normal window-close message by minimizing to the tray. A switcher that relies on that message waits until its time limit on every switch and then has to kill Steam. TcNo v4.0.10 runs `steam.exe -shutdown` instead ([`native_quit_windows.go`][tcno-quit]), and this app should do the same.

The slowness reported for TcNo was a window that froze for about 15 seconds with 30 accounts ([issue 263][tcno263]). The author closed that report in November 2026 because the rewrite in Go should fix it. The new version has not been timed here.

## Xbox app

The registry key `HKCU\Software\Microsoft\GamingServicesAuth` decides which account the Xbox app uses. It has two values: `Xuid`, the Xbox user ID, and `AccountIdV1`, the ID of the Microsoft account. Neither is a password or a token. A switch has four steps:

1. Close the Xbox app.
2. Stop the Windows service `GamingServices`.
3. Write the two values of the other account.
4. Start the service and the Xbox app.

Windows then fetches new Xbox tokens for that account by itself. In one test none of its old token files were left, and the switch still worked without a password. Administrator rights were not needed, because the service's permissions let any signed-in user stop and start it.

This was tested on the Windows 11 PC with two accounts that had both used the app before (app version 2701.1001.48.0, Gaming Services 39.120.8001.0):

| What was changed | Result |
| --- | --- |
| The registry key `XboxLive`, the token files in the Gaming Services folder and the app's own files, with and without a service restart | The app stayed on the old account |
| The two values, without a service restart | The app stayed on the old account |
| The two values and a service restart, with the app closed first | 4 of 4 switches worked. The new account was on the screen after 6.3 to 7.5 seconds |
| The same with the app left open | 3 of 3 switches worked, after 9.3 to 10.1 seconds. The app reloaded itself |

Writing the values and restarting the service took about 2 of those seconds. The rest is the Xbox app loading.

The same way signs the Xbox app out. On 2026-12-23 both values were deleted while the app was closed and the service stopped. In two of two rounds the Xbox app asked for a sign-in 3.1 to 3.4 seconds after it was opened, and the values did not come back in 40 seconds. With both values written again, it was signed in as before after 3.1 seconds, and the account of the Store did not change. The new sign-in itself and a restart of the PC in between were not tested.

The test script knew the first account by its gamertag in the app's window. It could not read the second account's gamertag. For that account it checked that the first gamertag was gone and that Windows had filled in the second account's ID. The owner also looked at the app once and saw the second account.

If a Microsoft update breaks this method, the official way can be automated: Sign out, Sign in, then pick the account from a list. On this PC that did not ask for a password.

### What is still unknown

- How long Windows keeps a Microsoft account signed in when nobody uses it.
- What a restart of `GamingServices` does to a game from the Xbox app that is running or installing. Until that is tested, the app should not switch at such a moment.

GitHub searches for an Xbox account switcher returned no repositories.

## Microsoft Store and Game Pass

The Xbox app on a PC uses two accounts ([Xbox Support][xbox-two]):

- The Xbox profile is used for friends, achievements, in-game purchases and game streaming.
- The Microsoft Store account provides the bought games and Game Pass. It has its own setting in the app: Settings, Account, "Change my Microsoft Store account".

The Xbox switch above changes only the profile. Game Pass stays with the Store account, and another profile on the same PC can play with it. Someone who has a separate Game Pass on each account also needs to change the Store account.

Using two different accounts is normal. According to Microsoft's guide for game developers, 10 to 15 percent of Xbox users on Windows have another account in the Microsoft Store app. The guide also says that a PC game's Store functions always belong to the account in the Microsoft Store app ([Xbox documentation][xbox-mismatch]).

The Store account is a single registry value: `PrimaryWebAccountId` in `HKCU\Software\Microsoft\Windows\CurrentVersion\Store`. It holds the ID of the Microsoft account, not a password or a token. A switch has three steps:

1. Close the Microsoft Store.
2. Write the ID of the other account.
3. Open the Store.

On the Windows 11 PC, the mail address in the Store's account menu showed which account it used:

| Switch | Result |
| --- | --- |
| First account to second account | The Store showed the second account after 3.5 seconds |
| Second account back to the first | The Store showed the first account after 3.0 seconds |

The Store did not ask for a password, administrator rights were not needed, and none of the other values in that registry key changed.

Windows also lists every Microsoft account it knows, with mail address and ID, in `HKCU\Software\Microsoft\IdentityCRL\UserExtendedProperties`. The app can offer those accounts for the Store without a new sign-in. For the Xbox app this is not enough, because `Xuid` appears only after an account has used the Xbox app once.

The idea comes from [MsStoreAccountSwitcher][msstore] (MIT license), which writes the same value. It also swaps the Store's settings file and token files, which was not needed here. Microsoft has an official call for this, `StoreConfiguration.SetStoreWebAccountId`, but only Microsoft's own apps are allowed to use it ([documentation][storeconfig]).

### The Xbox app during a Store switch

Changing the Store account can sign the Xbox app out. Three tests on the Windows 11 PC, with the Xbox app signed in as the first account, showed when:

| What was done | The Xbox app afterwards |
| --- | --- |
| The Store's value was changed while the Xbox app was open. Then the Xbox app was closed and opened again | Signed out. The two values in `GamingServicesAuth` were gone, and going back to the first Store account did not help. The owner had to sign in again, from a list and without a password |
| The Store and the Xbox app were closed and `GamingServices` was stopped. The Store's value and the two values of the Xbox profile were written, then the service and the Xbox app were started | Still signed in as the first account, also after one more restart of the app. It showed the notice "Your XBOX account is different from your Microsoft Store account." |
| The same steps, back to the first Store account | Still signed in. The notice was gone |

The notice shows that the Xbox app reads the Store account that was written this way. The tests do not show which of the steps in the second row prevents the sign-out, so the app should do all of them.

In both directions the profile was on the screen 11 seconds after the script began to close the apps. At least 4 of those seconds were fixed waits in the script.

## A window without a browser

The owner wants as little RAM and CPU use as possible, so the app's window will not contain a browser. A throwaway copy of the planned main window was drawn with [Slint][slint] 1.19.1, a GUI library for Rust, without using the graphics card. These are the numbers on the Linux PC with 30 accounts and their pictures loaded. Two runs differed by at most 0.1 MB and 0.01 seconds.

| State | The program's own RAM | CPU time |
| --- | --- | --- |
| In the background, window not opened yet | 4 MB | 0.06 s to start, then none |
| Window open | 6 MB | 0.05 s to open, then none |
| Window closed again | 6 MB | None |

With the shared system libraries and its own program file counted, the total was 32 MB. Starting the program, drawing the window with 7 accounts and saving it as a picture took about 0.09 seconds.

Names with emoji and names in Arabic, Chinese, Japanese, Korean and Russian were drawn correctly. Slint can be used under GPL-3.0, the license this app needs anyway. It can also show an icon next to the clock, so no second library is needed for that.

## How to build it

The owner chose to port [TcNo][tcno] v4.0.10 to Rust with [rust-anything][rustany] first, and then add the Xbox and login features. New code would have to relearn what TcNo already knows about each launcher. Its Epic switch is one example. It swaps a Windows credential together with Epic's login files, puts the old state back if a step fails, and keeps encrypted recovery copies ([`epic_new_launcher.go`][tcno-epic]).

TcNo is licensed under GPL-3.0, so a published port has to use GPL-3.0 too.

TcNo v4.0.10 has about 108,000 lines of Go and 55,000 lines of tests. Only a part of it switches accounts. Go's `deadcode` tool was run on a Windows build, starting from the functions that list, save, add, switch and forget accounts. The result was then cut down further, because the app leaves out TcNo's extras and does a few parts in its own way. About 11,000 of the 74,300 lines of functions remain, in 106 files. [`port/keep.txt`](../port/keep.txt) lists them.

rust-anything 6.3.0 was tried on the whole app:

| Question | Result |
| --- | --- |
| Can it plan the whole app? | Yes. It found 86,957 lines in 98 units and none is blocked. On Linux it must run with `GOOS=windows`, or it leaves out the Windows code without a warning |
| How much of the port can it compare with the original? | 308 of 651 public functions. The code that switches accounts is only partly covered: 31 of 58 in `internal/steam`, and 6 of 27 in `internal/basic`, which handles the other launchers |
| Are its generated test inputs enough? | No. In a small trial unit, a wrong port whose `unescape` function did nothing matched all 422 generated cases and passed the final check. After 19 realistic strings were added, it failed 23 of 460 cases. A correct port passed all 460 |

Most of the code to port does not depend on Windows. TcNo's Linux build contains 404 of the 527 functions, with 8,556 of the 11,114 lines, and only 5 of them check which system they run on. The other 123 exist only in its Windows files.

The Windows side can be compared on Linux too, through Wine 11.23. The tests ran without access to the home folder and the internet:

| What was run as a Windows program on the Linux PC | Result |
| --- | --- |
| rust-anything's recording of TcNo's package `internal/paths` | 1,108 calls in 7 seconds, the same number as on Linux |
| TcNo's own tests for the 14 packages of the port that have tests | 1,020 tests and subtests passed, 5 failed and 6 were skipped, in 25 seconds. Three failures come from Wine, which offers neither files that only their owner may open nor one property of shortcuts. One comes from the way the test folder was connected. The fifth test fails on Linux as well |
| A Rust test program for the target `x86_64-pc-windows-gnu`, built on Linux | It used Windows paths, and it wrote a registry value and read it back |
| A window drawn with Slint | It was built, but it stopped at the start, because it found no font in Wine |

The port therefore needs four rules:

1. Every unit gets inputs from TcNo's own tests or from real launcher files with the personal data removed.
2. Functions that give other results on Windows, or exist only there, are recorded as Windows programs. Wine can do that, and GitHub's Windows machines check the Rust functions against the same recordings.
3. rust-anything calls only public Go functions, and only 121 of the 527 are public. The others need a public function that calls them. Some also need something set up first. All 234 recorded calls of `AccountCacheDir` failed, because nobody had told TcNo where its data folder is.
4. Closing a launcher, writing the registry and swapping credentials cannot be checked by comparing return values. They are tested with the real launchers.

[accshift][accshift] (MIT license) is useful for comparison. It is a Rust switcher for Steam, Riot, Battle.net, Epic, Ubisoft and Roblox. It does not read `local.vdf` and has no Xbox support.

## Next tests on Windows

1. Measure the RAM and CPU use of the window.
2. Restart `GamingServices` while a game from the Xbox app is running, and again while one is installing.
3. Open Steam with an account that has less than 60 days left while the screen is locked, and see whether Steam renews the login.

[accshift]: https://github.com/klNuno/accshift
[msstore]: https://github.com/Mymumu/MsStoreAccountSwitcher
[pr654]: https://github.com/stardew-valley-dedicated-server/server/pull/654
[proto]: https://github.com/SteamTracking/Protobufs/blob/master/steam/steammessages_auth.steamclient.proto
[rustany]: https://github.com/erkamyaman/rust-anything
[slint]: https://github.com/slint-ui/slint
[ssa]: https://store.steampowered.com/subscriber_agreement/
[steamsession]: https://github.com/DoctorMcKay/node-steam-session/blob/master/src/LoginSession.ts
[steamuser]: https://github.com/DoctorMcKay/node-steam-user#renewrefreshtokens
[storeconfig]: https://learn.microsoft.com/en-us/uwp/api/windows.applicationmodel.store.preview.storeconfiguration
[swch]: https://github.com/Kabarab/swch/blob/main/src/auto_claim/native_steam.rs
[tcno]: https://github.com/TCNOco/TcNo-Acc-Switcher
[tcno-epic]: https://github.com/TCNOco/TcNo-Acc-Switcher/blob/v4.0.10/internal/basic/epic_new_launcher.go
[tcno-quit]: https://github.com/TCNOco/TcNo-Acc-Switcher/blob/v4.0.10/internal/steam/native_quit_windows.go
[tcno-switch]: https://github.com/TCNOco/TcNo-Acc-Switcher/blob/v4.0.10/internal/steam/switcher.go
[tcno196]: https://github.com/TCNOco/TcNo-Acc-Switcher/issues/196
[tcno263]: https://github.com/TCNOco/TcNo-Acc-Switcher/issues/263
[xbox-mismatch]: https://docs.xbox.com/publishing/xstore-commerce/xstore-mismatched-accounts
[xbox-two]: https://support.xbox.com/en-US/help/account-profile/manage-account/gaming-and-store-accounts
