# RASwitcher (Rust Account Switcher)

*   **Author:** Rockeyxx
*   **Status:** Approved
*   **Date:** 2026-12-22

--------------------------------------------------------------------------------

## Overview

RASwitcher is a desktop app that switches between saved accounts in game launchers such as Steam, Epic Games and Riot. Version 1 is for Windows, and a Linux version comes after it. The name is short for Rust Account Switcher, which is also the name of the repository. Users see only the short name, because Rust is also the name of a game and the full name could be taken for a tool for that game. RASwitcher is a Rust port of the switching logic in TcNo Account Switcher v4.0.10, a GPL-3.0 app written in Go. The interface is new, and it is a native window without a browser inside, so that it needs little RAM and CPU. Three features are new as well: Steam logins that do not expire from disuse, account switching in the official Xbox app, and account switching in the Microsoft Store.

## The Problem

**Saved Steam logins die.** A Steam login saved with "Remember me" lasts about 211 days. Steam renews it by itself, but only when that account is opened in roughly the last 60 days before it expires. An account opened 61 days before expiry and then left alone gets signed out. TcNo never reads this date, so its users find out when the login is already gone.

**There is no Xbox switcher.** Players with more than one Xbox profile sign out and in by hand in the Xbox app. TcNo does not support the Xbox app, and GitHub searches found no tool that does. The app also uses a second account, the Microsoft Store account, which provides the bought games and Game Pass. It is a separate setting, and TcNo does not change it either.

**Switching can be slow.** Steam needs time to close and start again, and a switcher can add its own delays on top. One known cause is closing Steam with a normal window-close message. Steam then only minimizes to the tray, so the switcher waits for its full time limit before it kills Steam. TcNo v4.0.10 already avoids this, and the port keeps its way of closing Steam. How long a switch takes in TcNo has not been measured.

**Why port TcNo.** Its code holds years of fixes for how each launcher behaves. For example, it already swaps Epic's Windows credential together with Epic's login files, rolls back when a step fails, and keeps an encrypted recovery copy.

The measurements behind this section are in [the feasibility note](../feasibility.md).

## Goals

1.  **Same switching as TcNo.** Steam and the 27 other launchers in TcNo v4.0.10's `Platforms.json` can be switched with the same result as TcNo on the same PC. The section Tools for the port lists every place where the app differs from TcNo on purpose.
2.  **Steam logins do not expire from disuse.** The app shows how many days each saved Steam login has left. A login is renewed when the app gets the chance to do it once during that login's last 60 days. The colors in the list and the Renew button show when a login comes close to its end. If the user turns the warning on, a Windows notification says so as well and has a Renew button. The warning is off by default, because turning it on makes Windows start the app 3 times a day without a window. The user sets how early, from 5 to 60 days before the end, and 20 is the default. More than 60 would not help, because Steam does not renew a login that early. The setting Renew automatically decides who starts the renewal:
    *   **Off**, the default. The user presses Renew.
    *   **While you're away.** The app opens Steam as that account and goes back, but only while nobody uses the PC and no game runs. It starts as soon as Steam can renew the login, so a notification comes only if this did not work.
3.  **Xbox app switching.** The user switches the official Xbox app from one saved account to another without typing a password. Only the Xbox profile changes, which holds friends and achievements. The Microsoft Store account stays as it is.
4.  **Microsoft Store switching.** The Microsoft Store is a launcher of its own, with its own saved accounts. Its account provides the bought games and Game Pass, so this is also how a user changes whose Game Pass the PC uses. No password is needed.
5.  **Fast and light.** With 30 saved accounts, the app's own work in a Steam switch takes less than 1 second. Steam's own closing and starting time does not count. An Xbox or Microsoft Store switch shows the other account within 10 seconds. The app uses less than 30 MB of RAM with its window open, and no CPU time while nothing happens.
6.  **Import from TcNo.** An Import button copies the accounts saved in TcNo, from version 4 or from the older C# version, which stores its files in a different layout. It never writes to TcNo's folder.
7.  **Own labels and pictures.** Each saved account can have its own label and picture, set right after it is added or later. The launcher's own name stays visible under the label, and nothing changes in the launcher.
8.  **Usage stats that stay on the PC.** The app counts switches per launcher and per account, and shows how long a switch takes on average. The user can turn this off or clear the numbers.
9.  **New interface.** No screen, stylesheet or script comes from TcNo's frontend. The window is dark, with launchers on the left and the saved accounts in a list. A black display on top shows the signed-in account and how many days its login has left. During a switch it shows the current step and the seconds passed, and labels and pictures are edited on it. The [clickable mockup](mockup.html) shows all of this. It also shows the launcher list, removing an account, the import, the settings, the stats, the questions that can come up during a switch, an update, the notification and the menu of the icon next to the clock.
10. **Easy to install and update.** A small installer sets the app up without administrator rights. While its window is open, the app looks for a new version and offers it.
11. **Ready to be public.** The source is published under GPL-3.0, and neither the files nor the git history contain personal data.
12. **Linux can follow.** Only the Windows layer and a few files of the window need Windows. Everything else compiles on Linux too and is tested there from the start.

## Non-Goals

*   TcNo's extras: the Steam Guard authenticator, the windows that open Steam's website signed in as a saved account, the CS2 server picker, Discord status and gamepad control.
*   Sending usage stats or crash reports to a server. TcNo can send both to its own.
*   A Linux version within version 1. It comes later, see Future Improvements.
*   A macOS version.
*   Xbox consoles and cloud gaming.
*   Saving passwords, or getting around a sign-in or a two-factor code.
*   Keeping a login alive after a password change or after the user signs out all devices. The launcher's servers end those logins.

## Open Questions

*   **What does an Xbox or Microsoft Store switch do to a running game or an installation?** It restarts the Windows service `GamingServices`. Until this is tested, the app refuses to switch while a game from the Xbox app runs. How to notice a running installation has to be found out as well.
*   **How long does Windows keep a Microsoft account signed in that nobody uses?** If Windows drops it, the user has to sign in to the Xbox app again.
*   **Does Xbox and Microsoft Store switching work on Windows 10?** It has been tried only on Windows 11. If check 5 fails on Windows 10, the app offers these two launchers only on Windows 11.
*   **Does Steam renew a login while the screen is locked?** Nothing measured so far covers this. Step 4 tries it first. If it does not work, While you're away waits for a quiet moment with an unlocked screen.
*   **Do other launchers store an expiry date the app can read?** Only Steam's has been found. Until another one is known, the display shows days for Steam accounts only.

## Critical User Journeys (CUJs)

### CUJ 1: Switch the Steam account

*   **Given**: Steam runs with account A, and account B is saved.
*   **When**: The user selects account B and presses Switch.
*   **Then**: Steam closes and starts again signed in as B. The app marks B as active. If a step fails before Steam is closed, nothing changes and the app says what went wrong.

### CUJ 2: Keep a Steam login alive

*   **Given**: Account B has not been opened for months. The user has turned the warning on, 20 days before a login ends. The window of the app is closed.
*   **When**: B's login has 20 days left.
*   **Then**: A Windows notification names B and the days left, and has a Renew button. The button opens Steam signed in as B, then signs the earlier account in again, which takes about 30 seconds. The app shows how long the new login lasts. If several logins are due, one notification lists them. If the user does nothing, it comes back the next day. With Renew automatically on, the app has renewed B weeks before, and the notification appears only if that did not work.

### CUJ 3: Switch the Xbox account

*   **Given**: Two Microsoft accounts are saved, and the Xbox app is signed in as the first one.
*   **When**: The user selects the second account and presses Switch.
*   **Then**: The Xbox app opens signed in as the second account. The Microsoft Store account has not changed. If a step fails, the first account is put back.

### CUJ 4: Change whose Game Pass is used

*   **Given**: The Microsoft Store is signed in as account A. Account B has Game Pass and is saved under Microsoft Store in the app.
*   **When**: The user selects account B under Microsoft Store and presses Switch.
*   **Then**: The Store opens signed in as B without asking for a password. The Xbox profile has not changed. If the Xbox app was open, it starts again and shows its own notice that the Xbox and Store accounts are different.

### CUJ 5: Move over from TcNo

*   **Given**: TcNo is installed with saved accounts, in version 4 or the older C# version.
*   **When**: The user presses Import from TcNo.
*   **Then**: The app lists what it found, copies the accounts the user selects, and reports any it could not copy. TcNo's folder is unchanged. The page says to use only one of the two apps from then on, because a launcher can replace a login, and the copy in the other app then stops working.

### CUJ 6: Add an account and label it

*   **Given**: The app is open and Steam is installed.
*   **When**: The user presses Add account and signs in to Steam in Steam's own window.
*   **Then**: The app notices the new account, saves it, and offers a label and a picture, both optional. The app never sees the password. If the user cancels, no account is added and the earlier account is signed in again.

## Technical Plan (Architecture)

### One program, three ways to start it

The app is a single program, `raswitcher.exe`. Each Windows user can run one copy of it, and only one copy on the whole PC does a job at a time, so two switches can never overlap. It can be started in three ways:

*   **The user opens it.** The window appears.
*   **Windows starts it every day**, if the user has turned on the warning or Renew automatically. It checks the Steam logins without showing a window and then ends.
*   **The user presses Renew in a notification.** The window opens and shows how the logins named in that notification are renewed.

If a copy is already running, the new one passes the request on and ends. It does this through a named pipe, the Windows channel for messages between programs. By default the app keeps running with an icon next to the clock when its window is closed. A switch from the menu of this icon runs without the window, which opens only for a question or a problem. If the user chooses Quit completely in Settings, nothing stays, and the daily start still brings the warnings if they are turned on. The setting Start with Windows, off by default, shows the icon as soon as the user signs in to Windows.

```text
   User opens the app     Windows, every day      Renew button in a notification
           |                      |                             |
           +----------------------+-----------------------------+
                                  |
                                  v
 +----------------------------------------------------------------------------+
 |  The app      (another copy is running? pass the request on and end)       |
 |                                                                            |
 |   Window thread                                   Worker thread            |
 |   window, icon next to       --- job --------->   one job at a time:       |
 |   the clock, notifications   <-- each step ----   switch, add, renew,      |
 |                                                   import                   |
 |                                                       |                    |
 |   core package (no window code)                       v                    |
 |   +-----------+---------------------+------------+--------------------+    |
 |   |  Steam    |  27 launchers from  |  Xbox app  |  Microsoft Store   |    |
 |   |           |  Platforms.json     |            |                    |    |
 |   +-----------+---------------------+------------+--------------------+    |
 |   |  System layer: programs, files, registry, services, credentials   |    |
 |   +-------------------------------------------------------------------+    |
 +----------------------------------------------------------------------------+
           |                          |                            |
           v                          v                            v
   The app's own folder:      The launchers' files,      Only while the window is
   settings, account list,    their registry values,     open: GitHub for a new
   encrypted login copies     and Windows services       version, picture servers
```

### Two code packages

*   **`core`** holds everything that works without a window: the launchers, the saved accounts, the settings and the system layer. Only the system layer touches programs, the registry, services, credentials and the network, and it tells the other parts where the launchers' folders are. Version 1 has such a layer for Windows, and the Linux version adds a second one behind the same interface. In tests a stand-in in memory takes its place and the folders are temporary ones, so most tests also run on Linux.
*   **`app`** holds the window, the icon next to the clock, the notifications and the start-up code. Slint 1.19.1 draws the window and the icon, without a browser and without the graphics card.

The window runs on one thread and jobs run on a second one, so the window never freezes during a switch. A job is a switch, a new account, a renewal or an import. Jobs run one after another and report each step to the window.

### What a switch does

Every launcher goes through the same six steps. The black display shows the current one.

1.  **Check.** The launcher is installed and nobody else on this PC has it open. The app may close it, there is enough space on the disk, and the target's saved login can be opened. For Xbox and the Microsoft Store, Windows must still know the account. Nothing has changed so far. If the login is missing or damaged, the app says so now and goes on only as a new sign-in.
2.  **Close the launcher.** If a game seems to be running, the app asks first.
3.  **Save the account that is signed in now**, because its login may have changed since the last switch. An account the app does not know yet is saved as well. TcNo skips such an account and then clears its login. If nobody is signed in, there is nothing to save. If the app cannot see who is signed in, it has asked about that before it closed anything.
4.  **Write the login of the target account.**
5.  **Start the launcher.**
6.  **Confirm the account.** Steam and the Xbox app show whether they accepted the login. If they refused it, the launcher stays open and the app waits for a new sign-in. The other launchers do not show this, so the app says only which account it has set.

If step 3 fails, the app just starts the launcher again, because nothing has changed. If step 4 fails, it first puts the previous account back. TcNo does this for Epic Games only, and for most launchers it goes on when a file could not be copied, deleted or written. Here every such error counts as a failed step, after a few seconds of new tries. If step 5 fails, the target account stays and the user can try the start again.

Before the first change, the app writes a note to disk. It names the account that was signed in before the job. In a switch the app deletes the note after step 5. In a renewal or a new sign-in it keeps the note until the whole job has ended, because the earlier account still has to come back. If the PC loses power in between, the next start of the app finds the note and puts the previous account back before it does anything else. If the launcher may have been used since then, the app asks first. If the earlier account is already signed in there, the app changes nothing and only says so.

Steps 4 and 6 differ per launcher:

| Launcher | What the app writes | How it confirms the account | Measured time |
| --- | --- | --- | --- |
| Steam | Which account is selected, in `loginusers.vdf`, `config.vdf` and the registry. With a status from the menu also `localconfig.vdf`. Steam keeps the logins itself | Steam's `connection_log.txt` says that the account logged on | About 10 seconds |
| 27 launchers | The files, registry values and Windows credentials that the launcher's recipe names | The launcher's files still name the account after the start. This does not prove that the launcher's server accepted the login. For 11 launchers the app can check only an ID file of its own, which shows no more than that the launcher runs | Not measured |
| Xbox app | Two registry values, then it restarts the service `GamingServices` | Windows fills in the account's ID under the registry key `XboxLive` | 6 to 8 seconds |
| Microsoft Store | One registry value for the Store. If the Xbox app is installed, also the two values of the current Xbox profile, then it restarts `GamingServices` | The value still names the account after the Store has opened | 3 to 4 seconds for the Store alone. 11 with the Xbox app, at least 4 of them fixed waits in the test script |

A recipe is one entry in TcNo's `Platforms.json`. It says where a launcher keeps its login and which programs belong to it. The file is built into the app in TcNo's own format, so later changes from TcNo can be taken over.

To find out whether a game is running, the app looks at four things: Steam's own registry value for a running game, the game programs named in the recipe, other programs with a window that the launcher has started, and whether something fills the whole screen. While a game from the Xbox app runs, an Xbox or Microsoft Store switch is refused.

A Microsoft Store switch has to protect the Xbox profile. In one test the Store's value was changed while the Xbox app was open, and the Xbox app signed itself out. So the app closes the Xbox app as well, and keeps `GamingServices` stopped while it writes the Store's value and the two values of the current Xbox profile. Then it starts the service, the Store, and the Xbox app if that was open. In a second test this kept the Xbox profile in both directions.

In a Steam switch, the app leaves the "remember me" mark of the other accounts alone. TcNo sets it to 0 for all of them. What that does to their logins has not been tested. Steam itself keeps the mark on more than one account at once.

### The menu of an account

A right-click on an account opens a menu. The Menu key and Shift+F10 open it for the selected account. Every launcher offers the switch, the change of name or picture, and removing the account. Steam also has these:

| Entry | What it does |
| --- | --- |
| Online, Away or Invisible | Switches, and friends see the account with this status. The app writes the status into `userdata\<number>\config\localconfig.vdf`, the file from which Steam takes it at its start |
| Switch in offline mode | Switches, and Steam starts without a connection. The marks for this in `loginusers.vdf` count for this start only, and the next normal switch takes them back |
| Switch and start a game | Shows the games installed on this PC. After the switch, Steam starts the chosen one |
| Copy profile link, Copy Steam ID | Copies it to the clipboard |

*   **Status.** It is written before the login. If the switch fails or is cancelled after that, the status stays, because it belongs to that account alone. If it cannot be set, the app asks before it closes Steam.
*   **Offline mode.** Steam's log cannot confirm an account that does not log on. So the display says "Steam starts in offline mode with this account." and the switch does not count in the stats.
*   **Game.** The list comes from Steam's own files on all drives, without Steam's own packages, and needs no internet. The game starts only when Steam has confirmed the account. If it was not started, the display says so and the switch stays. The log has the number of the game.
*   **Left out.** The account in use has no entries for a switch. An account whose login has ended has only the new sign-in. If the app finds this out during the switch, its question says that the choice in the menu does not count for the sign-in.
*   **Keys.** The arrow keys move, Enter chooses and Esc closes. In the list of games, letters find a game and Esc goes back to the menu.

### Adding an account

The user always signs in inside the launcher, so the app never sees a password.

*   **Steam and the 27 launchers.** The app saves the current account and clears the login, so the launcher opens its sign-in page. In Steam it clears only the selected account, and the saved logins stay. The app notices a new Steam account by itself. With the 27 other launchers it cannot tell reliably when a sign-in is complete, so the user presses "I'm signed in". Then the app closes the launcher if its recipe asks for that, saves the login and opens the launcher again.
*   **Xbox app.** RASwitcher signs the Xbox app out, and the user signs in with the other account there. The app notices the new account IDs in the registry and saves them.
*   **Microsoft Store.** Windows keeps a list of the Microsoft accounts it knows, and the app offers those at once. Any other account is added in the Store itself, the same way as in the Xbox app.

The user can also be asked to sign in to a saved account again. In both cases a sign-in can end like this:

| What happens | What the app does |
| --- | --- |
| The user presses "I'm signed in", but there is no login | The step stays, with the line "RASwitcher finds no login yet. Finish the sign-in first." |
| The account is already saved | It updates the login. Label and picture stay |
| The user signs in with another account than the one that was asked for | It saves the other account as well. The first one still needs a sign-in |
| The user signs in to Steam without "Remember me" | It saves the account and says that this login lasts only 30 days |
| The user presses Cancel | It always puts the earlier account back |

### Steam logins

**End dates.** Steam writes the end date of a login to `connection_log.txt` at every logon. The app reads these lines and remembers the last date of each account. It does not have to open the login itself for this. The days shown are the most a login can have, because Steam can also end one early. The app also checks whether `local.vdf` still has an entry for the account. If the entry is gone, the login has ended, whatever the date says.

An account without a date shows "unknown" and is treated like one that ends soon. Accounts that were not opened for a long time are the ones most likely to be missing from the log.

Steam also renews a login by itself when the user opens an account in its last 60 days, but it logs the new date only at the next logon. So if the entry in `local.vdf` has changed after such a logon, the app counts 210 days from it, the shortest life measured so far. As soon as Steam logs a date, only that date counts.

**Renew.** The button appears when a login has fewer than 60 days left or an unknown date. It renews all of these, and the login that ends first comes first. The app opens Steam as the account and waits until Steam has saved the login again in `local.vdf`. In the three renewals measured so far this took at most 4 seconds, and the app waits up to 60. Then it opens Steam as the same account once more, because Steam logs the new end date only then, and only this date proves the renewal. One account takes about 30 seconds. If Steam refuses a login, that login has ended and the next account follows. In the end the app always goes back to the earlier account. If Steam was closed before, it is closed again.

**Daily check.** One Windows task starts the app every day under the user's own account. If the PC was off or nobody was signed in at that time, the check runs later that day. The task exists only while a Steam account is saved and either the warning or Renew automatically is on. Both are off by default, so nothing runs in the background for a new user.

**Warning.** A login is due when it has reached the number of days in the warning setting, or when its date is unknown. All due logins appear in one notification a day. Its Renew button opens a link that Windows passes to the app. The link carries a random code that works once and only for that notification. Any other link just opens the window, so a website cannot make the app switch accounts.

**While you're away.** With this setting, the daily check does not wait for the warning day. It looks for every login that Steam can renew, which starts 59 days before the end. Then it waits until nobody uses the PC. That means the screen is locked, or there was no input for 5 minutes, and no game or full-screen program runs. If the user comes back, the app finishes the current account, goes back to the earlier one and stops. A login that is still not renewed on the warning day appears in a notification, also when the warning is turned off.

### What the app stores

Everything is in `%LocalAppData%\RASwitcher\`:

| File or folder | Content |
| --- | --- |
| `settings.json` | The settings |
| `accounts.json` | One entry per account: launcher, ID, name, label, picture, order, last use, number of switches and the end date of a Steam login |
| `Vault\` | Encrypted login copies of the 27 launchers |
| `Pictures\` | The pictures the user chose, and copies of the ones the launchers use |
| `Logs\` | Steps, times, error codes, and the file names of programs that did not close. No account names, IDs or logins |
| `switch.json`, `renew.json`, `pending.json`, `Update\` | Kept only for a while: the note of a running job, the latest notification, a job that waits for administrator rights, a downloaded update |

Logins for Steam, Xbox and the Microsoft Store are not copied, because Steam and Windows keep them. For those accounts the app stores only IDs and names. The name of a Microsoft account can be its mail address.

Outside this folder the app writes only to the launchers' own files, registry values and credentials. For 11 launchers it adds a small ID file next to the login, as TcNo does.

Each copy in `Vault` is encrypted with a random key of its own. Windows protects this key, so only the same Windows user on the same PC can open the copy, and a damaged file costs only one login. After Windows is reinstalled the copies cannot be opened any more, and the user has to sign in again. The same can happen when an administrator resets the password of the Windows account.

### Import, rights and network

**Import.** The app looks for TcNo's folder in its usual place, or the user points to it. It copies the accounts the user selects into its own files, in the same order. Their names become labels, because in TcNo the user can change them. Their pictures come along, notes do not. If TcNo encrypts its saved accounts, which is a setting there, the app asks the user to turn that off in TcNo first. After the import it reminds them to turn it on again.

**Rights.** The app runs without administrator rights. Sometimes it needs them: when a launcher runs as administrator, when a Windows service of the launcher does not stop, or when Windows does not let the app change the launcher's files. Then it offers to restart itself as administrator, as TcNo does. The new copy does only this one job, starts a normal copy again and ends. Seven launchers have such a service: EA app, GOG Galaxy, Meta Horizon Link, Oculus, Origin, Rockstar and Ubisoft Connect. If the Windows account has no administrator rights itself, the app asks the user to close the launcher by hand.

**Network.** The app goes online only while its window is open, and only for two things: missing account pictures and a new version. The pictures of Riot Games, Ubisoft, Discord, EA and Rockstar accounts are not on the PC, so the app downloads them like TcNo does. For the other launchers it uses the picture they keep on the PC, or a plain one. With the window closed the app makes no connection.

### Installer and updates

The installer is made with Inno Setup and needs no administrator rights. It puts the app into `%LocalAppData%\Programs\RASwitcher`, adds the Start menu entry without which Windows shows no notifications, and registers the link type that the Renew button uses. The daily Windows task depends on the settings, so the app creates and removes it itself. Uninstalling removes the task as well, and asks whether to delete the saved accounts.

While the window is open, the app asks GitHub at most once a day for the newest version. If there is one, an Update button appears. It downloads the new installer, checks its signature and starts it. Every installer is signed with a key that is never stored on GitHub, and the app refuses one without a valid signature. This matters because the app handles logins: someone who takes over the GitHub account must not be able to send a fake update to every user. The app also accepts a second key, which the owner keeps in another place. If the first key is lost or stolen, an update signed with the second one replaces it.

### How the code gets from Go to Rust

The port needs about 11,000 of the 74,300 lines of functions that TcNo compiles for Windows, and a small library that reads Steam's files. The rest is its interface, game statistics, the Steam Guard authenticator and other extras, and a few parts that this app does in its own way.

Most of these lines do not need Windows. In Rust, 424 of the 527 functions to port become code that compiles on any system, and this code is written first. The other 103 make up the Windows layer.

1.  A working copy of TcNo is cut down to those lines while it is still Go. TcNo's own tests show whether anything broke.
2.  [rust-anything](https://github.com/erkamyaman/rust-anything) ports it one unit at a time and compares each Rust function with the Go original on the same inputs. The inputs come from TcNo's tests and from real launcher files without personal data. What a Go function returns is recorded on Linux and on Windows. For Windows, Wine runs the Go code on the Linux PC.
3.  Closing a launcher, writing the registry and swapping credentials cannot be compared like that. They are tested with the real launchers on a Windows PC. Launchers that the owner does not use are only compared with TcNo's behavior, and the release notes name them.

The work goes in this order: the code for any system, Steam on Windows, the other 27 launchers, Renew and the warning, Xbox and Microsoft Store, import and stats, updates and the first release. Then comes the Linux version.

## Alternatives Considered

### Alternative A: New code instead of a port of TcNo

*   **Pros**: Any license would be possible. Nobody would have to cut down the Go code and compare each function with it.
*   **Cons**: Every launcher's special cases would have to be found again. TcNo already knows them, for example that Epic's login files work only together with a Windows credential.
*   **Reason for Rejection**: Rejected by author: TcNo has solved these problems over many years, and a port keeps those solutions.

### Alternative B: A window with a browser inside

*   **Pros**: The clickable mockup is a web page already, so most of it could become the real window.
*   **Cons**: On Windows such a window uses [WebView2](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/process-model), which starts the processes of the Edge browser next to the app: one for the browser, at least one for the page, and helpers such as the one for the graphics card.
*   **Reason for Rejection**: Rejected by author: the app has to use as little RAM and CPU as possible. On Linux, a copy of the planned window drawn with Slint used 6 MB of its own RAM and no CPU time while nothing happened. On Windows this still has to be measured.

### Alternative C: One switch for the Xbox profile and the Microsoft Store account

*   **Pros**: One click changes everything, and the Xbox app does not show its notice about two different accounts.
*   **Cons**: Game Pass would move with every switch. Someone who plays with a second profile on the first account's Game Pass would lose those games until they switch back.
*   **Reason for Rejection**: Rejected by author: the Xbox app and the Microsoft Store are two launchers in the app, so the user decides which account changes.

### Alternative D: Microsoft's official function for the Store account

*   **Pros**: [`SetStoreWebAccountId`](https://learn.microsoft.com/en-us/uwp/api/windows.applicationmodel.store.preview.storeconfiguration) is documented, so a Windows update is less likely to break it than a registry value.
*   **Cons**: Windows lets only Microsoft's own apps call it.
*   **Reason for Rejection**: This app cannot get the permission.

### Alternative E: Pressing Sign out and Sign in in the Xbox app

*   **Pros**: It uses only what the Xbox app offers to every user.
*   **Cons**: It depends on the app's layout and language. Some of its buttons react only to a real mouse click, so the switcher would have to move the user's mouse. Clicks made by a program could also alarm a game's anti-cheat software.
*   **Reason for Rejection**: Two registry values do the same without the mouse, in 6 to 8 seconds. If a Microsoft update breaks them, this is the fallback.

### Alternative F: Reading the end date from the Steam login itself

*   **Pros**: The date is exact and known at once, also for an account that has no line in Steam's log.
*   **Cons**: The app would have to decrypt every saved Steam login. Programs that steal logins do the same, so antivirus software could block the app.
*   **Reason for Rejection**: Steam's log holds the same date, and the app never has to decrypt a Steam login.

### Alternative G: A check that always runs, or that Windows starts when the PC is idle

*   **Pros**: An app that starts with Windows and stays could renew a login at the first quiet moment. Windows can also start an app by itself [when the PC is idle](https://learn.microsoft.com/en-us/windows/win32/taskschd/task-idle-conditions).
*   **Cons**: The first way uses RAM all day for a check that is needed once a day. With the second, Windows also wants the processor and the disks to be idle, so a long download would block it. It would also start the app on days when no login is due.
*   **Reason for Rejection**: One start a day is enough. The app stays and waits for a quiet moment only on days when a login is due.

### Alternative H: A password for the app, like TcNo's

*   **Pros**: It also protects the saved logins from someone who uses the same Windows account.
*   **Cons**: The user would type it every time the app starts. If the password is forgotten, every login copy in the app is lost.
*   **Reason for Rejection**: Rejected by author: a password at every start is too much for an app that should make switching faster, and forgetting it would lose every copy. Windows still protects the copies from other Windows users. The README says that somebody who can use the same Windows account can open them.

### Alternative I: One file without an installer

*   **Pros**: There is nothing to install, and the app can run from a USB stick.
*   **Cons**: Windows shows notifications only for an app with a Start menu entry, and the Renew button needs a registered link type. A single file would have to create both by itself, and they would stay behind when the user deletes the file.
*   **Reason for Rejection**: Rejected by author: a small installer sets this up, and uninstalling removes it.

### Alternative J: Never going online

*   **Pros**: The app would never contact any server, which is easy to check for a program that handles logins.
*   **Cons**: Users would have to look for new versions by themselves. Riot Games, Ubisoft, Discord, EA and Rockstar accounts would have no picture.
*   **Reason for Rejection**: Rejected by author: the app gets pictures and updates, but only while its window is open.

### Alternative K: Renewing a Steam login without opening Steam

*   **Pros**: Nothing appears on the screen, and it takes a few seconds. [Another Rust app](https://github.com/Kabarab/swch/blob/main/src/auto_claim/native_steam.rs) already makes the same call, with the renewal turned off.
*   **Cons**: The app would have to decrypt the saved login and act as Steam on Steam's network, because Steam [refuses a plain web request for these logins](https://github.com/DoctorMcKay/node-steam-session/blob/master/src/LoginSession.ts). Steam's agreement forbids that. The old login stops working at once, so if the connection or the PC fails before the new one is saved, the login is lost.
*   **Reason for Rejection**: It can lose the login that it should keep. While you're away renews the same logins by opening Steam, and that is what Steam expects.

## Non-Functional Requirements

### Security and privacy

*   **Saved logins.** Windows protects the copies for one Windows user on one PC. Another program of the same user can still read them, just as it can read the launchers' own files. The app cannot prevent that, and the README says so.
*   **Administrator rights.** The app sits in the user's own folder, where another program could replace it. So it never asks for administrator rights by itself, only after a question on the display that says why. When it has these rights, it still starts launchers with the user's normal rights, does nothing but the one job, and never downloads anything.
*   **Links.** Any website can open a link that begins with `raswitcher:`. Only a link with the one-time code of the latest notification starts a renewal. A link reaches the app as data and can never add a start option.
*   **Log.** It holds times, steps, error codes and the file names of programs that did not close, so a user can post it in a bug report.
*   **Updates.** The app installs only a newer version that is signed with the project's own key.
*   **Windows' warning.** The installer has no certificate from a public authority at first. Windows SmartScreen will warn people who download it, and the README explains the warning.
*   **Antivirus software.** The app copies login files, and so do programs that steal logins. Antivirus software could block it, even in the middle of a switch. So every launcher is tested with Microsoft Defender on, and each release is [sent to Microsoft](https://learn.microsoft.com/en-us/defender-xdr/submission-guide) for a check. The README says how to get an account back by hand: open the launcher and sign in.
*   **Steam's rules.** [Steam's agreement with its users](https://store.steampowered.com/subscriber_agreement/) forbids scripts, bots and other automation. A search in December 2026 found no statement by Valve about account switchers, and no report of an account that was closed because of one. The app does what a person can do by hand: it closes Steam, selects an account and opens Steam again. While you're away does this when nobody is at the PC, so a strict reader could count it as automation. It is off by default.

### Safety of the accounts

*   After a failed switch, the previous account is signed in again. If even that fails, the app says so and leaves the launcher open for a sign-in.
*   The app changes a launcher's files only while that launcher is closed. It checks this right before the first change and again after the last one. If the launcher was started in between, the switch counts as failed, and the app puts the previous account back.
*   Steam and a few other launchers keep their login in files that all Windows users of the PC share. If such a launcher is open for another signed-in Windows user, the app changes nothing. If two Windows users have the same Steam account, they also share its lines in Steam's log, so the days shown can belong to the other user's login.
*   All that is known about the 60 days comes from three renewals on two PCs. Steam renewed logins with 59 and 47 days left, and none with 60 or more. If a try brings no new date, the app leaves that login alone for 7 days, so it does not restart Steam every day for nothing.
*   Before it replaces `settings.json` or `accounts.json`, the app keeps the last good copy, and it uses that copy if the file is damaged. It does not overwrite a file that a newer version of the app has written.

### Anti-cheat software

The app asks Windows for the names and folders of running programs, which program started which one, and whether one runs as administrator. It does not read their memory or load code into them. The only keys it sends are for Discord and Spotify: Alt+F4 to close them, and before and after it the release of Alt and F4, so that no key stays pressed. It opens their window first and sends Alt+F4 only while that window is in front. TcNo also connects its own input to the window that was in front before, which can be a game. This app does not. If a game runs at that moment, the app asks first and says that the game could notice the key press.

### Compatibility

*   Version 1 runs on Windows 10 version 22H2 and Windows 11, both 64-bit.
*   Version 1 is in English. The texts are collected so that translations can be added.
*   Every action works with the keyboard, and Narrator, the screen reader in Windows, reads every control.
*   The window is sharp at every display scale. When animations are turned off in Windows, the window has none.

### Additional Resources

*   [Feasibility note](../feasibility.md) with all measurements on the two PCs
*   [`mockup.html`](mockup.html), the approved look with the texts of every screen
*   [`port/keep.txt`](../../port/keep.txt), the 527 functions to port, each with its Go file and its Rust file, and [`port/stubs.txt`](../../port/stubs.txt), the 90 functions that get a stand-in
*   [TcNo Account Switcher v4.0.10](https://github.com/TCNOco/TcNo-Acc-Switcher/tree/v4.0.10) and [rust-anything](https://github.com/erkamyaman/rust-anything)
*   Slint: [window](https://docs.slint.dev/latest/docs/slint/reference/window/window/) and [icon next to the clock](https://docs.slint.dev/latest/docs/slint/reference/window/systemtrayicon/)
*   Windows: [Task Scheduler](https://learn.microsoft.com/en-us/windows/win32/taskschd/task-scheduler-start-page), [notifications from desktop apps](https://learn.microsoft.com/en-us/windows/win32/shell/enable-desktop-toast-with-appusermodelid), [protecting data for one user](https://learn.microsoft.com/en-us/windows/win32/api/dpapi/nf-dpapi-cryptprotectdata) and [WinHTTP](https://learn.microsoft.com/en-us/windows/win32/winhttp/about-winhttp)
*   [Inno Setup help](https://jrsoftware.org/ishelp/)

### Future Improvements

*   **Linux.** The owner decides when this version comes. TcNo has Linux recipes for Steam, Discord and OBS Studio, but its Steam recipe does not know Steam as a Flatpak. Only 5 of the 527 functions check which system they run on, and the port keeps their Linux part. `port/keep.txt` was made from TcNo's Windows build, so its Linux functions have to be listed then. The Xbox app and the Microsoft Store exist only on Windows.
*   **Ten features of TcNo.** The owner chose them on 23 December 2026 for updates after version 1. They get a design of their own before anybody builds them:
    *   Themes.
    *   The languages that TcNo has, without its pirate English. About 410 texts have to be translated, and only 21 of them are the same in TcNo. AI translates them, the app says so, and people can correct them. Arabic, Hebrew and Persian also need a window that runs from right to left.
    *   Tags and notes for an account, and an order of the accounts that the user sets.
    *   A streamer mode that hides names and IDs.
    *   Desktop icons that switch to an account or start a game with it, and a command line.
    *   Start options for a launcher, also as administrator.
    *   Launchers that the user describes.
*   **Names for more launchers.** For 17 of the 27 launchers TcNo cannot read a name, so their accounts are called "Account 1", "Account 2" and so on until the user sets a label.
*   **A picture by dropping a file on the display.** Version 1 opens a file dialog.
*   **A certificate for the installer.** [SignPath Foundation](https://signpath.org/) signs open-source programs for free. This is possible once the repository is public.

## Detailed Implementation Plan

### Order of work

Each step ends with a program that builds and passes all tests. From step 2 on it can also be used. The riskiest part of a step comes first. The numbered checks are in the Verification Plan, and each group of files below names its step.

The code for any system comes first. It is most of the port, the Linux version needs it too, and it can be written and tested without Windows. The work happens on a Linux PC, and GitHub's Windows machines build and test every pull request. Only the numbered checks need a Windows PC with the real launchers. That PC is not always on, so `docs/testing-on-windows.md` collects the checks that wait for it, and the work goes on with the next part in the meantime.

The owner decided on 2026-12-22 not to test after each step. All checks on a Windows PC are done once, with the finished version. A script next to the program does the checks it can do alone, leads through the others and writes the results into a file. So a step counts as built when its code is merged and its tests pass, and the release waits until every check has passed.

| Step | What is built | What comes first, because it could fail | The step is done when |
| --- | --- | --- | --- |
| 1. Code for any system | The repository files, the tools for the port, `core` for Steam and the 27 recipes without the Windows layer, and the window with made-up accounts | One small unit from start to end: recorded for Linux and Windows, ported and compared. Then the window with 30 made-up accounts. It is built for Windows as well, so that its test in step 2 can be done as soon as the Windows PC is on | The ported functions match TcNo on both systems. The tests with the stand-in pass for Steam and all 27 recipes. `--demo` opens the window on Linux |
| 2. Steam on Windows | The Windows layer as far as Steam needs it, the window with real accounts, and the icon next to the clock | The window with 30 made-up accounts on Windows 11, and on Windows 10 in a virtual machine: RAM, moving, resizing and snapping to a screen edge. If a window without Windows' title bar cannot snap, the app uses that title bar in black, and its own bar stays below it with the search and the Update button | Checks 1, 2, 9 and 10 pass. Check 9 is repeated in every step that adds a page |
| 3. The other 27 launchers on Windows | The rest of the Windows layer, launcher list, pictures | Epic Games, because its recipe is the largest and also swaps a Windows credential. Then a launcher with a Windows service, such as EA app: if the service stops by itself after the launcher has closed, the app asks for administrator rights only when it does not | Check 2 passes with Epic Games, and check 3 for every launcher the owner uses |
| 4. Renew and the warning | Renew, daily check, notifications, installer | A notification whose button starts the closed app. It needs an installed copy. Then one renewal with a locked screen | Checks 4 and 8 pass |
| 5. Xbox app and Microsoft Store | Both launchers | What a restart of `GamingServices` does to a running game and to an installation. The owner agrees to this test beforehand. If it breaks an installation, the app also refuses to switch while one runs. If the app cannot notice an installation, both launchers' pages show the line "A switch interrupts installations of the Xbox app." The refusal while a game runs stays in version 1, whatever this test shows | Check 2 passes with both, and check 5 on Windows 11 and Windows 10 |
| 6. Import and stats | Import from TcNo, the stats page | A TcNo v4 folder and a folder of the C# version, both with made-up accounts | Check 6 passes |
| 7. Updates and the first release | Update button, signing, release build, README pictures | An installed test build that updates itself from a server on the same PC | Check 7 passes, and no other check is still waiting. A search through all files and commits for a list of names, addresses and IDs, which the owner keeps outside the repository, finds nothing. Then the owner publishes the repository and the release |

### Names, start options and limits

The program is `raswitcher.exe`. Its packages are `raswitcher-core` and `raswitcher`. Windows knows the app under the ID `Rockeyxx.RASwitcher`. Its daily task is called `RASwitcher login check` followed by the ID of the Windows user, because all users of a PC share the names of tasks. The named pipe is `\\.\pipe\RASwitcher-` followed by the same ID, and only that user can open it. A normal copy can also reach a copy that runs as administrator. This is safe, because the pipe knows only the four messages listed under `pipe.rs`. During a job the app holds the lock `Global\RASwitcher-job`, which counts for all users of the PC. If somebody else holds it, or Windows denies access to it, the job stops before anything has changed.

| Start option | Used by | What it does |
| --- | --- | --- |
| none | Start menu | Opens the window |
| `--tray` | Start with Windows | Shows only the icon next to the clock. If a copy runs already, nothing happens |
| `--daily` | The daily task | Checks the Steam logins without a window |
| `--link <address>` | Windows, when somebody opens a link that begins with `raswitcher:` | `raswitcher:renew?code=...` is the Renew button and renews the logins of that notification. `raswitcher:open` is a click on the notification itself and opens the window. If anything follows the address, the app only opens the window |
| `--resume <process ID> <user ID>` | The app, after the user agreed to administrator rights | Waits until the old copy has ended, does the job from `pending.json`, starts a normal copy and ends. If it runs as another Windows user than the one named, it changes nothing and says so |
| `--quit` | The installer | Asks a running copy to end. A wait for a sign-in then counts as Cancel, a renewal stops after the current account, and a waiting daily check ends at once. Quit in the icon's menu does the same |
| `--uninstall` | The uninstaller | Does the same, then removes the daily task and the entry for Start with Windows |
| `--demo` | Developers | Opens the window with made-up accounts. It exists only in builds with the feature `demo` |

| The app waits for | At most | What happens then |
| --- | --- | --- |
| Steam to finish an update of itself | No limit. The step is called "Waiting for Steam's update" | Cancel ends it. The app never closes Steam during an update by itself, and this time does not count for the limits below. While the previous account is put back, there is no Cancel. The app then stops after 10 minutes, says that the account was not put back, and offers to try again |
| Steam to close after `steam.exe -shutdown` | 5 seconds | It ends Steam's programs and waits 5 seconds more. If one still runs, the switch stops and nothing has changed |
| Another launcher to close after Windows' normal close message | 2 seconds for its visible windows, then 5 seconds for all windows | The same with that launcher's programs. The hidden windows come second, because OBS Studio breaks if one of them is closed. A launcher without a visible window gets the message for all windows at once. Both Epic launchers, Battle.net, Telegram and WhatsApp get no such message, as in TcNo. The app ends them at once |
| A launcher's Windows service to stop | 20 seconds | The app asks for administrator rights |
| Discord or Spotify to come to the front, so that it gets the Alt+F4 | 20 seconds | The app goes on without the keys |
| Discord or Spotify to close | 35 seconds, because Discord needs up to 26 to save its data | The app ends its programs and waits 5 seconds more. If one still runs, the switch stops and nothing has changed |
| The Xbox app or the Store to close | 20 seconds | The switch stops, nothing has changed |
| `GamingServices` to stop or start | 20 seconds | The switch fails and the previous account is put back. If Windows does not allow it, the app asks for administrator rights |
| A file that another program has locked | 5 seconds | The step fails |
| A launcher's program to appear after the start | 15 seconds | The problem "did not start" |
| Steam to log on | 60 seconds | Not confirmed. A renewal stops there and goes back to the earlier account, because the reason is Steam or the network and not this login |
| Steam to save the login again during a renewal | 60 seconds after the logon | Not renewed, the next account follows |
| Steam to log the new end date after its second start | 60 seconds | The app counts 210 days until Steam logs the date |
| The next automatic renewal, after Steam, the network or a crash has stopped one | 4 hours, and twice as long each time that this happens again, up to 7 days | The daily check tries again. If the user came back, it does not wait |
| Another launcher to still name the account 5 seconds after its start | 15 seconds | Not confirmed |
| The Xbox app to show the account | 30 seconds | Not confirmed |
| The Store to keep the account | 15 seconds | Not confirmed |
| The old copy to end after the restart as administrator | 30 seconds | The new copy ends and nothing has changed |
| The Riot Client to name the profile picture | 4 seconds | No picture |
| A picture from the internet | 10 seconds and 5 MB | The app shows the first letter of the name |
| GitHub to name the newest version | 10 seconds | No Update button. The app asks again the next day |
| The download of an update | 10 minutes | The problem "could not be downloaded" |
| A running copy to end before an update or an uninstall | 3 minutes | The installer says "RASwitcher is still busy. Close it and try again." and changes nothing |
| The user to sign in | No limit | Cancel ends it |

Not confirmed means that the launcher is open, but the app could not see the account in time. The display says so, for example "Steam is still starting. The account is not confirmed yet." Such a switch does not count in the stats.

### Saved data

All files are in `%LocalAppData%\RASwitcher\`. The JSON files have a `version`, which is 1.

```text
settings.json
  warn, warn_days        on or off (off); 5 to 60 in steps of 5 (20)
  renew                  off or away (off)
  on_close               icon or quit (icon)
  stats, stats_since     on or off (on); the day counting began or was last cleared
  launchers              per launcher: shown or not, program file chosen by the user
  known                  launchers the app has already looked for on this PC
  last_launcher, window  what was open last, position and size of the window
  last_update_check      time
  update_version         the newer version that was found, so that the Update button is
                         there again after a restart
  last_version           the version that ran last, for the note after an update

accounts.json
  per launcher
    switches, seconds    confirmed switches and their total time, for the average
    accounts             a list of
      id                 the launcher's own ID, or the one from the recipe;
                         for Xbox the Xuid, for the Store the ID of the Microsoft account
      puid               Xbox only: ID of the Microsoft account
      file               random name for its files in Vault and Pictures
      login, name        what the launcher calls the account
      label, picture     set by the user; empty means the launcher's own
      picture_url        address of the launcher's picture, read when the login was saved
      picture_from       address of the picture that is in Pictures; left out when empty
      order              position from the import, for accounts never used here
      last_used, uses    time of the last switch, number of switches
      ends, ends_from    last day of the login; logged by Steam or counted by the app
      entry              Steam only: checksum of its entry in local.vdf, to notice that
                         Steam has saved the login again
      removed_at         Steam only: removed here, but Steam has not been closed since

settings.last.json,      the last good copy of each, used when the file is damaged
accounts.last.json
settings.damaged.json,   a damaged file without a good copy. The app starts anew and never
accounts.damaged.json    reads it, but it can be repaired by hand

switch.json              the note of the running job: its kind, the launcher, the previous
                         account or nobody, the target, the start time, and whether the
                         job has opened the launcher again; for Steam, Xbox and the Store
                         also the values that were there before
renew.json               one-time code and its accounts, day of the last check and of the
                         last notification, when the last automatic renewal was stopped, and
                         per account its last try, the result, and whether the user knows it.
                         It has no second copy, because that could bring back a used code.
                         If it is damaged, no code is valid
pending.json             one job for the copy that runs as administrator: its kind, the
                         Windows user, the launcher, the accounts and the answers. Deleted
                         as soon as it is read, and ignored when it is older than 2 minutes

Vault\<launcher>\        one encrypted file per account of the 27 launchers
Vault\work\              unpacked files during a job, emptied at every start
Pictures\<launcher>\     the launcher's picture as <file>.png, the user's own as
                         <file>.user.png
Update\                  the downloaded installer, deleted after the update
Logs\raswitcher.log      up to 1 MB, then renamed to raswitcher.old.log
```

Launchers have their names from `Platforms.json`, plus `Xbox` and `Microsoft Store`. Times are in UTC, like `2026-12-22T06:00:00Z`. Checksums are CRC-32, because they only have to show that something has changed.

Start with Windows is not in `settings.json`. The app reads it from the registry entry that Windows itself uses.

### Launcher interface and problems

`Steam`, `Recipe`, `Xbox` and `Store` are the four kinds of launchers. Each one offers the same functions, and `switch.rs` calls them in the order of the six steps:

```text
find()             the launcher's program and folder, or nothing
accounts()         the accounts that Steam or Windows knows, with name and picture;
                   empty for the 27 launchers
signed_in()        nobody, one account, or somebody whose ID cannot be read
has_signed_out()   whether the launcher has thrown away its login, but an ID is left
check(target)      stops before anything has changed
close(answers)     ends the launcher's programs
save_current()     copies the login into Vault; Steam, Xbox and Store do nothing here
write(target)      writes the target's login, or an empty one for a new account
start(quietly)     opens the launcher; quietly means without Steam's window, for Renew
start_game(number) Steam only: starts an installed game, after a confirmed switch
new_sign_in()      the account that has signed in since the job began, or nothing;
                   the 27 launchers never know
confirm(target)    confirmed, refused or not confirmed
login_now(account) Steam only: its entry in local.vdf and the end date logged since the
                   start, for Renew
forget(account)    deletes the saved login
```

While a job waits for a sign-in, the second thread calls `new_sign_in()` once a second.

For the 27 launchers, nobody is signed in when none of the login files and registry values of the recipe exist, or when a required one is missing. Then nothing is saved, and the way back writes an empty login. If the files are there but the ID cannot be read, the app asks before it closes anything. For the 11 launchers with an ID file of the app's own, a missing ID file means a new account, which is saved like any other. If such a launcher was signed out but has kept its files, this adds an entry that does not work, and the user can remove it. If the account is saved already, and a file that its saved login has is gone, the launcher has signed out. Then nothing is saved either, so the good login stays.

For a new Xbox account, the app closes the Xbox app, stops `GamingServices`, deletes the two values of the profile and starts both again. The Xbox app then asks for a sign-in, and the display shows "Sign in with the new account in the Xbox app". The note of the job holds both values, so Cancel, a failure or a restart of the PC brings the earlier profile back. After the sign-in follows "The Xbox app is loading the account". This step shows its seconds and lasts at most 5, because the gamertag follows a moment after the ID. If it comes later, the next look at the account shows it. The key `XboxLive` goes on naming the old account after a sign-out, so only the two values decide who is signed in.

The app cannot sign a user out of the Store. For a new account it opens the Store instead, and the display follows what the user does: "Step 1 of 3: Sign out in the Store", "Step 2 of 3: Now sign in to the new account" and "Step 3 of 3: Keeping your Xbox account signed in". The last step is left out if nobody is signed in to the Xbox app. Each step goes into the log.

A job stops when it meets a problem. The display then shows a title, one sentence and at most two buttons. The left button changes nothing. If the user agrees, the window sends the same job again with the answer.

| Problem | Title and sentence, with Steam as the example | Buttons |
| --- | --- | --- |
| A game runs | **A game is running.** The switch closes Steam, and the game closes with it. | Cancel, Switch anyway |
| A program that the launcher has started has a window open | **Fortnite is still open.** Epic Games started it, and the switch closes both. | Cancel, Switch anyway |
| A program fills the whole screen | **A full-screen program is running.** If it is a game from Steam, the switch closes it. | Cancel, Switch anyway |
| A game runs, and the launcher is Discord or Spotify | **A game is running.** RASwitcher closes Discord with Alt+F4, and the game could notice that key press. | Cancel, Switch anyway |
| An Xbox game runs | **An Xbox game is running.** Close it first. The switch restarts a part of Windows that the game needs. | OK |
| The launcher did not close | **Steam did not close.** Nothing was changed. You are still signed in as Grizzly. | Leave it, Try again |
| A job for the Store could not close the Xbox app | **The Xbox app did not close.** Nothing was changed. You are still signed in as Grizzly. | Leave it, Try again |
| It runs as administrator | **Steam runs as administrator.** RASwitcher needs the same rights to close it. Windows will ask you. | Cancel, Restart as administrator |
| Its Windows service does not stop, or Windows does not let the app change its files | **EA app needs administrator rights.** RASwitcher cannot switch it without them. Windows will ask you. | Cancel, Restart as administrator |
| The user said no when Windows asked | **Nothing was changed.** RASwitcher did not get administrator rights. | OK |
| The Windows account itself has no administrator rights | **RASwitcher can't close Steam from this Windows account.** Close it yourself, then switch again. | OK |
| It was not found | **Steam was not found.** Choose its program file. | Cancel, Choose program |
| The saved login is missing or damaged | **Coyote needs a new sign-in.** Its saved login is missing or damaged. | Cancel, Sign in |
| The status from the menu cannot be set | **The status of Jellyfish can't be set.** Steam has no readable settings for it on this PC. Friends would see its last status. | Cancel, Switch anyway |
| Windows does not know the Microsoft account any more | **Windows no longer knows this account.** Sign in to it once more. | Cancel, Sign in |
| A file of the launcher and its backup cannot be read | **Steam's account list can't be read.** Nothing was changed. | OK |
| The disk is too full | **Not enough space on drive C.** RASwitcher needs 2 GB to save the login of Coyote. | OK |
| A step failed after the writing began | **The switch failed.** You are signed in as Grizzly again. | Leave it, Try again |
| The previous account could not be put back | **Grizzly could not be put back.** Sign in in Steam's own window. | OK |
| The launcher does not start | **Steam did not start.** The switch is done, and Steam will open as Jellyfish. | Leave it, Try again |
| A Windows service of the launcher does not start again | **Part of Ubisoft Connect did not start.** It runs in the background, and Ubisoft Connect may need it. If Try again does not help, restart your PC. | Leave it, Try again |
| The app was ended during the last job, and the launcher may have been used since | **The last switch was interrupted.** RASwitcher can close Steam and sign Grizzly in again. | Leave it, Sign Grizzly in |
| The same, but the launcher already shows the account from before that job | **You are already signed in as Grizzly.** Nothing was changed. Always switch here, not in Steam, so that RASwitcher can save the login first. | OK |
| The launcher is open for another Windows user, and all users share its login files | **Steam is open in another Windows account.** Both use the same files. Close it there first. | OK |
| RASwitcher does a job for another Windows user | **RASwitcher is busy in another Windows account.** Try again when it is done there. | OK |
| Somebody is signed in, but the app cannot read who it is | **RASwitcher can't see who is signed in to EA app.** The switch signs this account out without saving its login. | Cancel, Switch anyway |
| TcNo's folder was not found | **TcNo was not found.** Choose its folder. | Cancel, Choose folder |
| TcNo encrypts its saved accounts | **TcNo has encrypted its accounts.** Turn this off in TcNo, then import again. | OK |
| An update cannot be downloaded | **The update could not be downloaded.** You still have version 1.2.2. | Leave it, Try again |
| An update was downloaded, but its installer cannot be written or started | **The update could not be installed.** You still have version 1.2.2. | Leave it, Try again |
| Its signature is wrong | **This update is not genuine.** RASwitcher did not install it. | OK |
| A picture cannot be used | **This picture can't be used.** It is damaged or larger than 20 MB. | OK |
| `accounts.json` is damaged and has no good copy | **Your account list is damaged.** There is no good backup, so please add your accounts again. Your launchers stay signed in. | OK |
| `settings.json` or `accounts.json` comes from a newer version | **A newer RASwitcher has saved your data.** Install that version again. | Quit |

If nobody was signed in before, the sentences leave out the name, for example "Nothing was changed." or "Nobody is signed in, as before."

After a switch of the Xbox app or the Store, the service is always `GamingServices`. The text then says "Part of the Xbox app did not start" and "Xbox games need it". The damaged account list is reported at each start of the app, until there is a new one. If the last job was interrupted, that account is put back first.

A login that Steam or the Xbox app refuses is not a problem of this kind. The job goes on with the step "Waiting for you to sign in" and a Cancel button, as in the mockup. If the app already knows that a login has ended, its button says "Sign in to" instead of "Switch to". A renewal never waits for a sign-in. At its end the display names each login that Steam did not renew or has ended.

### Target Files to Create/Modify

Every file below is new, except where the table says Modify or Done. A file with Done came into the repository together with this design. Paths start at the repository root.

#### 1. Repository, build and documents

*   **Step**: 1. `about.toml` and `about.hbs` follow in step 4, `release.yml` and the README pictures in step 7
*   **Type / Scope**: build configuration and documents
*   **Proposed Changes**:

| File | What it contains and why |
| --- | --- |
| `Cargo.toml` | The workspace with both packages, all library versions in one place, Rust edition 2024, at least Rust 1.95, license GPL-3.0-only. `unsafe` code is an error outside `crates/core/src/os/windows/` and `crates/app/src/os/`. Release builds must not use `panic = "abort"`, because a job that crashes still has to put the previous account back |
| `Cargo.lock` | The exact version of every library, so all builds use the same code |
| `.cargo/config.toml` | Builds the C runtime into `raswitcher.exe`. Otherwise users would need a Visual C++ package from Microsoft |
| `rust-toolchain.toml` | Rust 1.100.1 with `rustfmt`, `clippy` and the target `x86_64-pc-windows-gnu`. With this target the Linux PC checks the code for Windows and runs its tests through Wine. GitHub builds the released program with Microsoft's tools |
| `deny.toml` | Rules for `cargo deny`: licenses that fit GPL-3.0, no libraries with known security holes, nothing from outside crates.io |
| `about.toml`, `about.hbs` | Settings and page layout for `cargo about`, which collects the license texts of all libraries. Most of these licenses ask for that. The installer puts the page next to `raswitcher.exe` |
| `.gitignore` (Modify) | Also ignores `/target/` and `/port/work/` |
| `.gitattributes` | Line endings are LF. Test cases and sample launcher files are never converted, because tests compare them byte by byte |
| `LICENSE` | The text of GPL-3.0 |
| `NOTICE.md` | TcNo's copyright line and what was changed, `steam-go` (MIT), Slint (used under GPL-3.0), the fonts (OFL) with their source and the command that cut them to the weights below, Simple Icons (CC0), and that all logos belong to their owners |
| `README.md` | What the app does, how to install it, what Windows' warning means, where the data is, how to build it (with the installer from step 4 on), credits, how to get an account back by hand, that anybody who can use the same Windows account can open the saved logins, and the limits. One limit is the 11 launchers without a readable account ID, see `unique_id.rs` |
| `SECURITY.md` | How to report a security hole, what the app reads, writes and deletes, among it a leftover game file in Ubisoft's folder, which keys it sends to Discord and Spotify, and every server it contacts |
| `CONTRIBUTING.md` | The rules for problems, ideas and pull requests: nothing goes directly to `main`, tests for each change, no private data, and the license |
| `AGENTS.md` (Modify) | The new status, and the commands for build and tests |
| `.github/workflows/ci.yml` | For every pull request: format, lints, tests and `cargo deny` on Linux, build, lints, tests and coverage on Windows. Actions are pinned to full commit IDs |
| `.github/workflows/programs.yml` | Started by hand: builds `raswitcher.exe` with and without the feature `demo`. Both can be downloaded for 7 days, so the Windows PC needs no build tools. It also makes the download `RASwitcher-test` for the final tests, which is kept for 30 days |
| `.github/workflows/release.yml` | For a version tag: builds `raswitcher.exe`, downloads Inno Setup 7.1.1 and checks it against a fixed SHA-256, builds the installer, prints its SHA-256 and puts it into a draft release. It calls `installer.yml`, which also builds and tries the installer for pull requests, and only its last job may write to the repository |
| `docs/designs/raswitcher.md` (Done) | This design |
| `docs/designs/mockup.html` (Done) | The approved mockup, so that it is there on every PC. Drawn pictures replace its sample photos |
| `docs/feasibility.md` (Done) | The new size of the port, what Wine can test on Linux, and why the app does not renew a login without opening Steam |
| `docs/testing-on-windows.md` | The numbered checks from the Verification Plan with room for date, Windows version and result, which of them still wait, the programs that the Windows PC needs for them, how to set up the virtual machine with Windows 10, and a list of who tested which launcher |
| `docs/images/accounts.png`, `docs/images/switch.png`, `docs/images/settings.png` | Pictures for the README. They are taken with `--demo`, so they show no real account |

#### 2. Tools for the port

*   **Step**: 1
*   **Type / Scope**: a Go program and lists that are used while porting. Nothing here is part of the app
*   **Proposed Changes**:

| File | What it contains and why |
| --- | --- |
| `port/README.md` | The commands of the port from start to end, with Go 1.27, rust-anything 6.3.0 and Wine 11 on the Linux PC, and how to take over a later version of TcNo: compare both versions of the files in `keep.txt`, record new cases, port the changed functions. It also holds the list of intended differences below |
| `port/keep.txt` (Done) | The 527 functions to port. For each one it names the Go file, the line, the number of lines and the Rust file |
| `port/sandbox.sh` | Runs Go, rust-anything and Wine without the home folder and without the internet. TcNo's code deletes and replaces login files, and rust-anything calls it with made-up inputs, so it must never reach a real launcher. Wine also changes the file types of the desktop |
| `port/cut/main.go`, `port/cut/go.mod`, `port/cut/go.sum` | Copies TcNo to `port/work/`, removes every function that is not in `keep.txt`, adds the stand-ins, and removes tests that need a removed function. It prints how many tests it removed. rust-anything calls only public functions, and only 121 of the 527 are public. For the others the copy gets a public function that calls them. Such a function also sets what they expect, for example TcNo's data folder. It stops when a kept function calls something that is neither in the list nor a stand-in |
| `port/inputs/*.jsonl` | Inputs written by hand for functions whose recorded cases are too weak, for example text with special characters |
| `port/stubs.txt` (Done) | The 90 functions that the kept code calls but the app replaces, such as TcNo's log, stats and messages, and what the stand-in of each one returns. Most do nothing. The others return what the code after them needs, for example the real `Platforms.json`, the closing method of the recipe, or a folder of the test |
| `port/stubs/<package>/stubs.go` for `accountindex`, `actionlog`, `basic`, `crashlog`, `platform`, `profileimage`, `security`, `stability`, `stats`, `steam`, `steam/accountstore`, `tray` and `winutil` | These stand-ins in Go |

Intended differences to Go. First the direct port is compared and must show none. Then the change is made, new tests replace the recorded cases that no longer fit, and `port/README.md` names them:

| File | What the app does differently |
| --- | --- |
| `error.rs` | Windows' errors are recognized by their number, such as 5, 32, 33 and 740. TcNo looks for English words, which are missing on a Windows in another language |
| `fsutil.rs` | A restored file goes into a temporary file first, gets its old time back and then replaces the live file. Links are not followed. TcNo writes into the live file, and the file gets the current time |
| `fsutil.rs`, `safe_delete.rs` | Only `*` and `?` make a pattern, as the owner decided. `[` and `]` are normal characters, so a launcher in a folder such as `D:\[Games]` works. In TcNo, `[Games]` stands for one of these letters. No recipe has a `[` in a path |
| `paths.rs` | The Documents folder is the one that Windows names, so it is found when OneDrive has moved it |
| `recipe/save.rs`, `recipe/clear.rs`, `recipe/restore.rs` | A file or registry value that exists but cannot be copied, deleted or written fails the step. TcNo often only logs this. Files are handled in a fixed order |
| `recipe/save.rs` | Two accounts of a launcher may have the same name |
| `recipe/clear.rs` | Files that Add account deletes in addition to the login, such as four cookie files of Battle.net, are moved aside and come back after Cancel. If one of them did not exist before, Cancel deletes the one that the sign-in has created |
| `recipe/unique_id.rs` | When the user signs in to a saved account again, the account keeps its ID. TcNo makes a new one. Add account also deletes the ID file of OBS Studio, whose recipe clears nothing |
| `recipe/select.rs`, `recipe/overrides.rs` | Only the text of the changed value is replaced, and every other byte stays. TcNo writes the whole YAML file again. Ubisoft's own setting is changed only while Ubisoft Connect is closed. TcNo also changes it while the launcher runs |
| `recipe/install.rs` | The two versions of the Epic Games Launcher are told apart by the folder of the program. Spotify and WhatsApp count as installed only if Windows has their package. In TcNo they always do. Oculus is hidden when Meta Horizon Link is found |
| `recipe/epic.rs` | It writes no recovery copies to `SessionRecovery`, because `Vault` and the note of the job cover the same case. Epic's browser files, which it moves aside during a switch, are deleted when the switch has ended. In TcNo they stay for the next three switches |
| `recipe/leveldb.rs` | It always reads a temporary copy. TcNo makes one only if the database is locked |
| `recipe/registry_dump.rs` | A registry value that exists but is empty stays empty when a login is restored, and keeps its type. TcNo deletes it. A value that did not exist is deleted. In copies from TcNo, an empty text means that the value did not exist. The owner decided this |
| `recipe/pictures.rs` | The picture of a GOG Galaxy account is found. TcNo looks for it one folder too high |
| `recipe/launcher_data.rs` | The address of a picture has to begin with https, and the name of the server has to match exactly. TcNo also accepts http, and for Rockstar it looks for the name anywhere in the address |
| `steam/login_users.rs`, `steam/vdf.rs` | The "remember me" marks of the other accounts stay. So do fields that TcNo does not know, and empty values. A damaged `loginusers.vdf` never replaces its backup |
| `steam/root.rs` | It also reads the value `SteamPath` that Steam keeps in the registry, so a Steam folder on another drive is found |
| `steam/process.rs` | Steam's own Windows service is left alone. TcNo tries to stop it, which fails without administrator rights. If Steam does not run, nothing is started to close it |
| `import/index.rs`, `import/riot.rs` | Old data is converted in memory and goes to RASwitcher's own files. TcNo writes the new list and a backup into its folder |
| `os/windows/process.rs` | Programs of other signed-in Windows users are left alone. A program with a general name is closed only if its file is in the launcher's folder |
| `os/windows/electron.rs` | It never connects its input to another window (`AttachThreadInput`). If the launcher's window does not come to the front, no keys are sent |

#### 3. Base files of `core`

*   **Step**: 1. The sign for Store games in `games.rs` follows in step 3
*   **Type / Scope**: Rust library `raswitcher-core`, in `crates/core/`
*   **Proposed Changes**: The second column shows how many lines come from TcNo. The last column shows how a file is checked:
    *   **Go**: rust-anything compares its functions with the Go originals, for Linux and for Windows, and the recorded cases stay as tests. For functions the tool cannot compare, such as those that take a pointer, TcNo's own tests are rewritten in Rust.
    *   **Tests**: own tests with made-up data.
    *   **Windows**: tests that run only on Windows, and the numbered checks.

| File in `crates/core/` | From TcNo | What it does | Checked by |
| --- | --- | --- | --- |
| `Cargo.toml` | | Package and libraries, see the table below | |
| `src/lib.rs` | | The parts that the window may use | |
| `src/error.rs` | 50 | One error type with the problems above, the step and a code for the log. It recognizes Windows' errors by number | Go, Tests |
| `src/fsutil.rs` | 259 | Reads, writes, copies and finds files. A new version goes into a temporary file first, is written to the disk completely and then replaces the old one. A locked file is tried again for 5 seconds, except for a picture, because no job may wait for one. It does not follow links | Go |
| `src/safe_delete.rs` | 132 | Refuses to delete a drive, a user folder itself, or a path with a placeholder that was not filled in | Go |
| `src/paths.rs` | 186 | Fills in placeholders such as `%AppData%` and makes safe file names | Go |
| `src/registry.rs` | 225 | Turns registry values into text and back, so that they can be saved with a login | Go |
| `src/lnk.rs` | 236 | Reads Start menu shortcuts to find a launcher | Go |
| `src/log.rs` | | Writes the log. It accepts only fixed texts, numbers, error codes and the file names of programs that did not close, so that no account name can get in. A file name with unusual signs becomes "other". Of an error from Windows it writes the number and leaves the text out, because the text can contain a folder name | Tests |
| `src/dates.rs` | | Days left, "3 weeks ago", and the date format of Steam's log. It counts full days, so a login with 59 days and 23 hours left has 59 | Tests |
| `src/settings.rs` | | `settings.json`, with the last good copy and the rule for files of a newer version | Tests |
| `src/accounts.rs` | 54 | `accounts.json`: labels, order, last use, counts and average time. The signed-in account comes first, then the last used ones. It is listed even before its login has been saved for the first time | Go, Tests |
| `src/picture.rs` | | Turns a PNG, JPEG, WebP, GIF or BMP file of up to 20 MB into a square PNG with 256 pixels per side. It also keeps a copy of the picture that a launcher has on the PC. The job waits for it at most a second, and a picture that fails never fails the job | Tests |
| `src/vault.rs` | 102 | Packs the files of a login as TcNo does, with their times, and encrypts them in pieces of 1 MB, so that a large login needs little RAM. Each file begins with its own random key, which Windows protects. The new copy goes next to the old one, is opened once as a test and only then replaces it. It refuses paths that lead out of the folder. A copy that Windows can no longer open stays, and the account needs a new sign-in | Go, Tests |
| `src/journal.rs` | | `switch.json`, the note of the running job. It is on the disk before the first change, also before `GamingServices` is stopped. Every start of the app looks for it before any other job, also with `--tray`, `--daily` or a link. If the job had not opened the launcher again and nobody has used it since, the app starts `GamingServices` again if it is stopped, writes the login of the previous account, or an empty one if nobody was signed in, and deletes the note. Otherwise it waits for the window. If `signed_in()` then names the previous account, the app writes and saves nothing, deletes the note and says that this account is already signed in, as the owner decided. The login there is newer than the saved copy, and the next switch saves it. In every other case the app asks first. A login that is only half there never has a name, because `write` deletes the ID first and writes it last. For a launcher that cannot do that, the app always asks. The launcher counts as used when it is open, when one of its login files is newer than the note, or when a registry value is neither the old nor the new one. This repair never saves the files that it finds | Tests |
| `src/launcher.rs` | | The launcher interface and the list of all launchers | |
| `src/switch.rs` | 34 | The six steps, adding an account with the results in the table above, and the way back after a failure | Tests |
| `src/jobs.rs` | | The jobs, their steps, the lock for the whole PC, answers to questions, Cancel, and `pending.json` | Tests |
| `src/jobs/web_pictures.rs` | | Lists the accounts whose picture is missing or has another address, and loads one from the servers that `SECURITY.md` lists. It writes nothing if the account was removed in the meantime | Tests |
| `src/games.rs` | | Whether a game runs and whether the user is away, by the rules below | Tests, Windows |

`games.rs` knows these signs of a running game:

| Sign | Counts for |
| --- | --- |
| Steam's registry value `RunningAppID` is not 0 | Steam. If it is 431960, which is Wallpaper Engine, the question names this program, because it ends together with Steam. It does not count for Discord and Spotify |
| One of these programs runs: `EscapeFromTarkov.exe`, `League of Legends.exe`, `LoR.exe`, `VALORANT.exe`, `VALORANT-Win64-Shipping.exe`, `MTGA.exe`, `Albion-Online.exe`, `RobloxPlayerBeta.exe` | The launcher whose recipe names the program |
| A program runs from a Store package that contains `MicrosoftGame.config`, or from a folder named `XboxGames` or `ModifiableWindowsApps` | Xbox and Microsoft Store |
| A program runs that the launcher has started and that its recipe does not name, and it has a window of its own, also a minimized one | That launcher. Not for Xbox and Microsoft Store, because these two switches leave such programs open |
| Windows' function `SHQueryUserNotificationState` answers 2, 3 or 4, which means that something fills the whole screen | Every launcher |
| Any of these signs | Discord and Spotify, because closing them sends a key press. Also the check whether the user is away |

For the third sign, Store packages with a name that begins with `Microsoft.Gaming` or `Microsoft.Xbox` do not count, or the open Xbox app would look like a game. In Roblox the launcher and the game are the same program, so the app asks whenever Roblox is open.

The user is away when there is no such sign, and the screen is locked (answer 1 of the same function) or there was no input for 5 minutes.

| Library | Version | Used for |
| --- | --- | --- |
| `windows`, `windows-registry` | 0.101.0 | Calls to Windows, registry |
| `serde`, `serde_json` | 1.0.230, 1.0.157 | The app's own files |
| `gjson`, `serde_yaml_ng`, `regex` | 0.8.1, 0.10.0, 1.13.2 | Values in the launchers' files |
| `aes-gcm`, `aead-stream`, `flate2`, `tar`, `getrandom` | 0.11.1, 0.6.0, 1.1.11, 0.4.47, 0.4.4 | The encrypted copies |
| `rusty-leveldb` | 4.0.2 | Discord's account data |
| `sha1`, `base64`, `crc32fast` | 0.11.0, 0.23.1, 1.5.6 | Account IDs, the names of Steam's login entries, and checksums |
| `time` | 0.3.55 | Dates |
| `image` | 0.25.10 | Pictures |
| `tempfile` | 3.27.0 | Only in tests |

#### 4. Steam

*   **Step**: 1, and step 2 tries them with the real Steam. `renew.rs` and `daily.rs` follow in step 4
*   **Type / Scope**: part of `raswitcher-core`
*   **Proposed Changes**:

| File in `crates/core/src/steam/` | From TcNo | What it does | Checked by |
| --- | --- | --- | --- |
| `mod.rs` | 279 | The launcher functions for Steam. It writes `AutoLoginUser` and `RememberPassword` to the registry, and `AlwaysShowUserChooser` with the value 0 to `config.vdf`. It leaves the "remember me" mark of the other accounts alone. Names come from `loginusers.vdf` and pictures from Steam's folder `config\avatarcache` | Tests |
| `vdf.rs` | 101 and 401 from `steam-go` | Reads and writes Steam's text files. Fields it does not know stay as they are, and a file with an error is never written | Go |
| `login_users.rs` | 360 | `loginusers.vdf`: selects the target, restores a row that Steam has lost, takes out removed accounts and keeps a backup in `loginusers.vdf_last`. It changes only the marks for this in the text it has read. If the file is damaged, it goes on with the backup, and it replaces the backup only after it could read the file. An account that was removed while Steam ran is taken out as soon as the app finds Steam closed: in the next switch, at the start of the app, when the window gets the focus, or in the daily check. A removed account comes back when Steam shows a later logon | Go |
| `root.rs` | 194 | Finds Steam's folder: the one of the program that the user chose, the one that Steam names in the registry, the usual places | Go |
| `local_config.rs` | | Writes the status that friends see into `localconfig.vdf`. It changes only this number or adds its entry, and never writes a damaged file | Tests |
| `library.rs` | | The installed games, from `libraryfolders.vdf` and the `appmanifest_*.acf` files of all drives. A damaged file is left out. Partly from TcNo's `games.go`, without the names from the internet | Tests |
| `process.rs` | 168 | Closes Steam and starts it. Closing means `steam.exe`, `steamwebhelper.exe` and `GameOverlayUI.exe`, and is skipped if none of them runs. If the last lines of Steam's `bootstrap_log.txt` show an update that has not ended, it waits for the end first. After the start it watches for up to 15 seconds and starts Steam once more if it disappears. The watch ends as soon as the account is confirmed, or in offline mode as soon as Steam draws its window, so it cannot undo a later switch | Windows |
| `end_dates.rs` | | Reads end dates, logons and refusals from `connection_log*.txt`. The newest date that Steam has logged always counts. Only if the entry in `local.vdf` has changed after a later logon with fewer than 60 days left, the app counts 210 days from that logon, until Steam logs the next date. The same goes for a new account, whose first sign-in with a password has no date in the log. Steam saves a login some seconds after the logon, so a missing entry counts only after a minute. If Steam refused the login after the last logon, it has ended | Tests |
| `connect_cache.rs` | | Finds the entry of an account in `local.vdf`. The file tells whether the entry is there and whether it changed, and removes it for a removed account | Tests |
| `renew.rs` | | The renewal by opening Steam, for one account after the other, then back to the earlier one. If nobody was signed in before, Steam stays closed with nobody selected. If the log already shows 60 days or more at the first logon, nothing is left to do for that account, and the app says that it did not need a renewal. Before each close, also on the way back, it asks about a running game, because the user can have started one in between. It also keeps `renew.json` | Tests |
| `daily.rs` | | The rules of the daily check, which stand in part 10, as one function: from the time, the settings, the end dates, `renew.json`, the last input and running games it answers whether to notify, renew, wait or end | Tests |

Three words describe the days left:

*   **Can be renewed**: fewer than 60 days left or an unknown date, and not ended. The Renew button and Renew automatically cover these logins.
*   **Due**: can be renewed, and has reached the warning setting or has an unknown date. The notification names these logins. With the setting at 60, a login is due from 59 days on.
*   **Ended**: its date has passed, Steam refused it after its last logon, or its entry is gone. Only a new sign-in helps.

The app counts full days. On the last day it shows "Last day", and "Expired" only after the end.

What the app reads in Steam's files. These names come from both test PCs. Valve does not document them:

| What | Where |
| --- | --- |
| Saved logins | `%LocalAppData%\Steam\local.vdf`, in the section `MachineUserConfigStore`, `Software`, `Valve`, `Steam`, `ConnectCache`. If this section is missing, the app trusts only the dates. If the whole file is missing, an account that Steam's list has lost too counts as ended |
| Name of an entry | The CRC-32 of the account name in lower case, as 8 hexadecimal digits, followed by the digit 1. An entry without leading zeros counts too |
| Content of an entry | The login, protected by Windows for this user. The app only compares it with the last one it saw, and never opens it |
| End date | `logs\connection_log*.txt` in Steam's folder: `[2026-08-01 18:00:05] ... Using JWT <number>, persistence: 1, steamid: [U:1:<account number>], issued: Sat Aug  1 18:00:03 2026, expiry: Sun Feb 28 18:00:03 2027`. The times are local, and a day with one digit has a space in front |
| Logon | The same file: `[U:1:<account number>] RecvMsgClientLogOnResponse() : processing complete` |
| Refusal | The same file: `[U:1:<account number>] RecvMsgClientLogOnResponse() : [I:0:0] 'License expired'`, or `'Access Denied'`. Any other answer means that the logon is not confirmed |
| Steam's own update | `logs\bootstrap_log.txt`: it begins with `Downloading update` and ends with `Update complete, launching Steam...` or `Shutdown`. These lines come from the Linux PC. Step 2 compares them with the file on the Windows PC |

#### 5. The 27 launchers from TcNo

*   **Step**: 1, and step 3 tries them with the real launchers
*   **Type / Scope**: part of `raswitcher-core`
*   **Proposed Changes**:

| File in `crates/core/` | From TcNo | What it does | Checked by |
| --- | --- | --- | --- |
| `data/Platforms.json` | the file itself | TcNo's recipes, unchanged, so a later version can be copied over it | |
| `src/recipe/mod.rs` | 248 | The launcher functions for a recipe. `check` opens the saved copy of the target and looks whether the disk has twice the space that the files of the current login need. `close` also waits until the launcher's Windows service has ended | Tests |
| `src/recipe/catalog.rs` | 231 | Reads the recipes. It also holds the names and icons that the recipes lack, see below | Go |
| `src/recipe/install.rs` | 490 | Finds a launcher: the program the user chose, the usual places, the Start menu. At the first start the app shows every launcher it finds, except the 9 that TcNo turns off by default. If it finds none, it shows Steam. Later it looks only for launchers that an update has added. Both versions of the Epic Games Launcher have the same name in the Start menu, so the folder of the program decides which recipe is used: a program below `Portal\Binaries\` belongs to `Epic Games (Legacy)`, any other to `Epic Games`. Oculus gives way to Meta Horizon Link, see below. Spotify and WhatsApp are found by the Store package that their recipe opens | Go, Windows |
| `src/recipe/save.rs` | 435 | Copies files, registry values and credentials of the signed-in account, and checks that required files are there. A file is required if the recipe says so, or if the recipe names it in full and the saved copy of this account has it. After "I'm signed in" the second rule does not count. So if an update of a launcher drops a file for good, one new sign-in is enough | Go |
| `src/recipe/restore.rs` | 205 | Puts such a copy back, and the files keep their old times. The recipes of EA app, Riot Games and Rockstar take the newest file to find out who is signed in | Go |
| `src/recipe/clear.rs` | 201 | Clears the login, so that the launcher opens its sign-in page. The Ubisoft recipe also names a file that Rainbow Six Siege leaves behind for the last account, `multiexe\RainbowSix.exe` in the folder of the game. The app finds it before it closes the launcher and deletes it before the start, as TcNo does. If the file is locked, the switch goes on | Go |
| `src/recipe/run.rs` | 200 | Closes and starts the launcher the way the recipe says | Windows |
| `src/recipe/session_paths.rs` | 343 | Which files belong to a login. It refuses paths outside the launcher's folders | Go |
| `src/recipe/unique_id.rs` | 422 | Finds the ID of the signed-in account. 11 launchers have no ID the app can read, so it puts an ID file of its own next to the login, as TcNo does. The file has TcNo's name, because that name stands in the recipes. If the user changes the account inside such a launcher, that file stays, and the next switch would save the new login under the old account. The page of these launchers therefore says "Change accounts only here. RASwitcher can't see who is signed in." For a new account the app deletes the ID file first. If the user signs in to a saved account again, the app writes the ID file of that account before it saves. It cannot notice here when the user signs in with a different account, so the waiting step names the one it expects | Go |
| `src/recipe/select.rs` | 235 | Takes one value out of a JSON or YAML file or a login token. It also replaces one value in such a file. `gjson` returns a value as a part of the text, which gives its place. In YAML files it is the line of the key | Go |
| `src/recipe/variables.rs`, `src/recipe/transforms.rs` | 274, 235 | Fill in the variables of a recipe and change text as it asks | Go |
| `src/recipe/leveldb.rs` | 274 | Reads Discord's database from a temporary copy, because opening it would change files | Go |
| `src/recipe/sqlite.rs` | 534 | TcNo's small reader for SQLite files | Go |
| `src/recipe/registry_dump.rs` | 157 | Registry values of a login as JSON | Go |
| `src/recipe/overrides.rs` | 149 | Sets one value in a launcher's own settings. Only the Ubisoft recipe needs it, so that Ubisoft Connect really ends when its window is closed. The app does this before each start, while the launcher is closed. If the line does not look as expected, the file stays as it is | Go |
| `src/recipe/epic.rs` | 599 | The new Epic Games Launcher: login files together with the Windows credential. If one of them cannot be written, both go back. During a switch it moves Epic's browser files into a folder next to them, whose name begins with `.raswitcher-`, and deletes that folder when the switch has ended | Go, Windows |
| `src/recipe/launcher_data.rs` | 451 | Names, IDs and pictures from the cache files of EA, Rockstar and GeForce NOW | Go |
| `src/recipe/riot.rs` | 103 | Asks the running Riot Client for the number of the profile picture | Go, Windows |
| `src/recipe/pictures.rs` | 411 | Where the picture of an account comes from. It reads the address while the login is saved, because later the launcher's files belong to another account. It accepts only addresses on the servers that `SECURITY.md` lists: `raw.communitydragon.org` for Riot Games, `avatars.ubisoft.com`, `cdn.discordapp.com` and, for Rockstar, `prod-avatars.akamaized.net`. TcNo takes EA's server from EA's cache files. Step 3 looks there which one it is, and until it is in the list, EA accounts show the first letter | Go |

The names in the recipes are also the shown names, with six exceptions: EA app (`EA Desktop`), Battle.net (`BattleNet`), Ubisoft Connect (`Ubisoft`), GeForce NOW (`GeForce Now`), Spotify (`Spotify (Windows Store)`) and WhatsApp (`WhatsApp (Microsoft Store)`). The recipes also say what is special about a launcher:

| What is special | Launchers |
| --- | --- |
| Hidden at first | Discord, Discord Canary, Discord PTB, GeForce NOW, OBS Studio, PS Remote Play, Spotify, Telegram Desktop, WhatsApp |
| ID file of the app's own | Arena Breakout: Infinite, Delta Force, GeForce NOW, Jagex, Meta Horizon Link, OBS Studio, Oculus, Origin, PS Remote Play, Telegram Desktop, WhatsApp |
| A Windows service, so that a switch can need administrator rights | EA app, GOG Galaxy, Meta Horizon Link, Oculus, Origin, Rockstar, Ubisoft Connect |
| Ended at once, without a close message | Battle.net, both Epic launchers, Telegram Desktop, WhatsApp |
| Closed with Alt+F4 | Discord, Discord Canary, Discord PTB, Spotify |
| Files that all Windows users of the PC share | Arena Breakout: Infinite, Delta Force, EA app, GOG Galaxy, Origin, Rockstar, Ubisoft Connect (its log), and Telegram Desktop if it is not in the user's own folder. The app sees this from the paths in the recipe |
| Picture from the internet | Discord, Discord Canary, Discord PTB, EA app, Riot Games, Rockstar, Ubisoft Connect |

Meta Horizon Link is the new name of Oculus, and TcNo has a recipe for each. The owner decided that Oculus does not appear anywhere in the app when Meta Horizon Link is found, because both keep a part of the login in the folder `%AppData%\Oculus\sessions`, so a switch in one would also change the other. If only the old program is there, Oculus appears like every other launcher. If neither is there, the Add launcher page offers only Meta Horizon Link. The saved accounts of Oculus stay on the PC while it is hidden, and they come back when the new program is gone. An interrupted switch of Oculus is still repaired, and Oculus is in the window until then. If Oculus was in the window, Meta Horizon Link takes its place there after an update of the program, until the user turns it off.

#### 6. Xbox app and Microsoft Store

*   **Step**: 5
*   **Type / Scope**: part of `raswitcher-core`, all new
*   **Proposed Changes**:

| File in `crates/core/src/microsoft/` | What it does | Checked by |
| --- | --- | --- |
| `mod.rs` | Closes and opens both apps. It ends each program that has the package name of the app, by its ID, until all of them have been gone for 2 seconds. Programs of the same name that belong to another app stay, and so does what the Xbox app has started, such as Steam from its library. Windows runs parts of an app in helpers such as `RuntimeBroker.exe`, which can outlive it. They are ended too, but one alone does not mean that the app is open | Tests, Windows |
| `accounts.rs` | The Microsoft accounts that Windows knows, with mail address and ID, from the registry key `IdentityCRL\UserExtendedProperties`. An account with several addresses is one row. It shows the address in `XboxLive\UserName` if that is one of them, otherwise the first | Tests |
| `gaming_services.rs` | Stops and starts the service `GamingServices`. On the test PC every signed-in user may do that. If Windows refuses it, the app asks for administrator rights. The service is always started again, also after a failure, and at the next start if the app was ended in between | Tests, Windows |
| `xbox.rs` | The launcher functions for the Xbox app. It writes `Xuid` and `AccountIdV1` to the key `GamingServicesAuth` while the service is stopped, and confirms the account with the key `XboxLive`, where it also finds the gamertag. Version 1 does not read the Xbox picture. It shows the first letter of the name until the user sets a picture | Tests, Windows |
| `store.rs` | The launcher functions for the Store. It closes both apps and stops the service, writes `PrimaryWebAccountId` and the two values of the current Xbox profile, and starts everything again. It reads these two values right before it stops the service, so this also works with a profile that RASwitcher does not know. If the Xbox app is missing or signed out, it writes only the Store's value | Tests, Windows |

The names in Windows, as found on the test PC. Microsoft does not document them:

| What | Where |
| --- | --- |
| Accounts that Windows knows | `HKCU\Software\Microsoft\IdentityCRL\UserExtendedProperties\<mail address>`: `puid`, the ID of the Microsoft account. Two addresses of one account have the same ID |
| Xbox profile in use | `HKCU\Software\Microsoft\GamingServicesAuth`: `Xuid` (QWORD) and `AccountIdV1` (text, the `puid` in upper case) |
| Xbox profile that Windows reports | `HKCU\Software\Microsoft\XboxLive`: `AccountId`, `Xuid`, `UserName`, `Gamertag` and `UniqueModernGamertag` (all text) |
| Store account | `HKCU\Software\Microsoft\Windows\CurrentVersion\Store`: `PrimaryWebAccountId` (text, the `puid` in upper case) |
| Xbox app | The package `Microsoft.GamingApp_8wekyb3d8bbwe`, opened with `shell:AppsFolder\` and the app ID that Windows names for the package. Its service is `GamingServices` |
| Microsoft Store | The package `Microsoft.WindowsStore_8wekyb3d8bbwe`, opened with `ms-windows-store://home` |

#### 7. Import from TcNo

*   **Step**: 1 for the functions from TcNo, 6 for the rest
*   **Type / Scope**: part of `raswitcher-core`
*   **Proposed Changes**:

| File in `crates/core/src/import/` | From TcNo | What it does | Checked by |
| --- | --- | --- | --- |
| `mod.rs` | 76 | Finds TcNo's folder, also in a folder that the user names | Go, Tests |
| `accounts.rs` | | Lists the accounts and copies the chosen ones in the same order, by the rules below | Tests |
| `saved.rs` | | Says whose login it is and whether a switch could use it, and copies it into the layout of version 4 | Tests |
| `steam.rs` | | Reads TcNo's own list of Steam accounts | Tests |
| `pictures.rs` | | Finds the picture of an account from version 4 or the C# version | Tests |
| `index.rs` | 178 | Reads the account list of version 4 and of the C# version. It converts the old one only in memory | Go |
| `riot.rs` | 80 | Converts older Riot logins to the new layout in a temporary copy | Go |

Rules of the import:

*   The name in TcNo becomes the label.
*   A picture that TcNo 4 marks as chosen by the user becomes the user's own picture. The C# version did not mark its pictures, and TcNo 4 leaves them in their old folder. So a picture without the mark comes along by two rules. A copy of one of TcNo's default pictures never does. If the launcher's own picture can replace it later, it counts as the launcher's picture, otherwise as the user's own. The user can remove their own picture, but not the launcher's.
*   An account is listed as "Needs a new sign-in" and cannot be selected if a required file is missing, if it has no login file except the ID file, or if its files do not say whose login it is. The last one is so for Rockstar accounts of the C# version.
*   An account is listed as "Launcher not found" and cannot be selected if its launcher is not on this PC. A launcher that gets an account is shown from then on.
*   The ID comes from the files of the login, because the C# version made up some IDs. If TcNo has an account twice, the one with the launcher's own ID counts, or else the one used last.
*   The copy of a login is checked in RASwitcher's work folder before it is saved. An account that cannot be copied leaves nothing behind, the others still come, and the page marks it with "Could not be copied".
*   A Steam account is listed only if Steam's own list has lost it. TcNo keeps a second list in `LoginCache\Steam\accounts.json`. After the import it says "Expired" if Steam has no saved login for it, and its button says "Sign in to".
*   The "Epic Games" of the C# version is today's `Epic Games (Legacy)`. The file `GameUserSettings.ini` in the account's folder shows this.
*   TcNo's saved accounts are encrypted if `savedAccountDataEncrypted` is true in `Security\security.json`. Then nothing can be imported until the user has turned this off in TcNo. A TcNo password alone does not matter.

#### 8. System layer

*   **Step**: 1 for `mod.rs` and `fake.rs`, 2 for the folder `windows`. Its files `electron.rs`, `credential.rs`, `protect.rs`, `service.rs`, `package.rs` and `http.rs` follow in step 3
*   **Type / Scope**: part of `raswitcher-core`. Only the folder `windows` contains `unsafe` code. The Linux version gets a folder `linux` next to it
*   **Proposed Changes**:

| File in `crates/core/src/os/` | From TcNo | What it does | Checked by |
| --- | --- | --- | --- |
| `mod.rs` | | The interface: programs, registry, services, credentials, protected data, Store packages, session, folders, network, time | |
| `fake.rs` | | The stand-in for tests: programs that can refuse to close, a registry in memory, a clock that a test can move, servers with fixed answers | |
| `windows/mod.rs` | | Puts the Windows parts together | |
| `windows/process.rs` | 687 | Lists programs, and closes them by their process ID together with the programs they have started. It asks for the fewest rights that Windows offers for this. It counts programs in the user's own Windows session, and the launcher's services, which Windows runs in session 0. It never closes a launcher that runs for another signed-in Windows user. If all users share its login files, the switch then stops before anything has changed. Other programs are also called `Launcher.exe` (Rockstar), `Client.exe` or `Fixer.exe` (Meta Horizon Link). These three count only if their file is below the folder that contains the launcher's own folder, for example below `Rockstar Games` | Windows |
| `windows/electron.rs` | 297 | Closes Discord and Spotify in the same order as TcNo. It starts the program again, because that opens its window even from the tray, and waits for the window. After 450 ms it checks twice, in at most 12 tries, that this window is in front. It releases Alt and F4, sends Alt+F4 and releases both again. It brings the earlier window back to the front, sends Windows' normal close message and waits. What still runs after that is ended | Windows |
| `windows/launch.rs` | 471 | Starts programs with the user's normal rights, also when the app runs as administrator. If a launcher itself needs administrator rights (error 740), the app uses Windows' normal open function, and Windows asks the user | Windows |
| `windows/registry.rs` | 446 | Reads and writes the registry | Windows |
| `windows/credential.rs` | 143 | Reads and writes Windows credentials | Windows |
| `windows/protect.rs` | 48 | Windows' protection of data for one user | Windows |
| `windows/service.rs` | | Reads the state of a Windows service, stops it and starts it. It asks Windows only for the rights to do that, because a normal user gets no others. It never ends a service by force | Windows |
| `windows/package.rs` | | Tells whether a Store package is installed, finds its running programs and opens a Store app | Windows |
| `windows/session.rs` | | Whether the screen is locked or a program fills it, and the time of the last input. Keeps the PC awake during a job | Windows |
| `windows/restart.rs` | 111 | Starts the app again as administrator. The old copy ends only after Windows has started the new one, and the new one waits for that | Windows |
| `windows/folders.rs` | | The user's folders as Windows names them, such as AppData, Documents and the Start menu | Windows |
| `windows/http.rs` | | Web requests with Windows' own WinHTTP, only over https and only to the servers that the caller names, also after a redirect. Builds with the feature `demo` also accept http from the same PC. A certificate that Windows does not trust is accepted only from the Riot Client at `127.0.0.1`, without a proxy and without redirects | Windows |

#### 9. Tests of `core`

*   **Step**: each test is written together with the code it checks
*   **Type / Scope**: Rust tests with made-up data
*   **Proposed Changes**:

| File in `crates/core/` | What it tests |
| --- | --- |
| `tests/port_cases.rs`, `tests/cases/*.jsonl` | Runs every recorded case against the Rust functions. There is one case file for each Rust file marked Go. Where TcNo gives other results on Windows, mostly because of paths, there are two, for example `paths.linux.jsonl` and `paths.windows.jsonl`. Each of them runs only on its own system |
| `tests/files/` | Made-up files of each launcher and lines of Steam's logs |
| `tests/switch.rs` | The six steps with the stand-in. Each step fails once, and a job crashes once in each. Afterwards the earlier account must be signed in, or the target if step 4 was complete. The app is ended before, during and after step 4, while it waits for a sign-in and on the way back, and the next start must do what the note says, with the launcher closed, open, or used in between. Also: every result of a sign-in, nobody signed in, an ID that cannot be read, an account the app does not know yet, a file locked by another program in steps 3 and 4, a launcher that starts again in between, one that runs for another Windows user, and a full disk |
| `tests/recipes.rs` | For each of the 27 recipes: save account A, add account B, switch to A. Files, registry and credentials must be the same as at the start, with the exceptions below. Then remove B, and nothing of it may be left. A launcher that is signed out must not replace a saved login. Riot Games has two files with settings, and the older one belongs to another account. Every single change fails once, and the app is ended before every one. Afterwards one of the two accounts has its whole login |
| `tests/steam.rs` | Selecting and removing accounts, a damaged `loginusers.vdf` with and without a good backup, end dates from log lines, 60 and 59 days left, Renew with a moved clock, refusal by Steam, a login that Steam has renewed without RASwitcher, every rule of the daily check, and a switch with a status, in offline mode or with a game |
| `tests/data_files.rs` | A damaged `settings.json` and `accounts.json`, both from a newer version, labels, and the stats: a switch that is not confirmed does not count, and turning off and clearing work |
| `tests/microsoft.rs` | Both switches, the Xbox values during a Store switch, an account with two addresses, a service that Windows does not let the app stop, the refusal while an Xbox game runs |
| `tests/import.rs` | Both TcNo versions, an older Riot login, an older Epic login, an account without login files, and a folder with encrypted accounts. The TcNo folder must be unchanged byte by byte |
| `tests/windows_layer.rs` | Only on Windows: closing and starting the dummy launcher, a locked file, registry, credentials and protected data under test names |
| `tests/speed.rs` | A Steam switch with 30 accounts and the stand-in takes less than 1 second |
| `examples/dummy_launcher.rs` | A small program that acts as a launcher. It can close at once, slowly or not at all |

Five recipes do not restore everything, and `tests/recipes.rs` expects this:

*   Arena Breakout: Infinite and Delta Force have one saved file for two live files, one of which belongs to the Steam version. Both get the same content.
*   Battle.net keeps only the first mail address of its list.
*   Ubisoft Connect has the one changed line in `settings.yaml`.
*   The new Epic Games Launcher has an empty browser folder `EBWebView`.

#### 10. The app

*   **Step**: 1. `tray.rs`, `pipe.rs`, `dialog.rs` and `autostart.rs` follow in step 2, `daily.rs`, `toast.rs` and `task.rs` in step 4, `update.rs` in step 7
*   **Type / Scope**: Rust program `raswitcher`, in `crates/app/`, all new
*   **Proposed Changes**:

| File in `crates/app/` | What it does and why |
| --- | --- |
| `Cargo.toml` | Package and libraries: `raswitcher-core`, `slint` and `slint-build` 1.19.1 with only the software renderer, `windows` 0.101.0, `raw-window-handle` 0.6.2, `minisign-verify` 0.3.2, `winresource` 0.1.34, and `i-slint-backend-testing` 1.19.1 for tests |
| `build.rs` | Translates the window files to Rust and puts icon, version and manifest into `raswitcher.exe`. The manifest asks for normal rights and sharp drawing at every scale |
| `src/main.rs` | Reads the start option and passes it on if another copy runs. Otherwise it looks for the note of an interrupted job and then starts the window, the icon or the daily check |
| `src/start.rs` | The start options as data, with tests. An unknown option or link opens the window, and so does a Renew link with a wrong, old or used code |
| `src/worker.rs` | The second thread. It does one job at a time and reports each step to the window. A Renew that arrives during a job waits until the job has ended. A third thread loads the missing pictures, one after the other and only while the window is open, so that no job waits for them |
| `src/window.rs` | Connects the window to jobs and settings. It reads the accounts again when the window gets the focus, but not twice within 3 seconds, so nothing runs on a timer |
| `src/views.rs` | Turns accounts and settings into rows for the window: search in labels and names, order, color by days left, stats |
| `src/menu.rs` | What the menu of an account offers, and finding a game by its first letters |
| `src/texts.rs` | All texts that do not stand in a `.slint` file: steps, problems, notes, notifications |
| `src/tray.rs` | The icon next to the clock with the 5 accounts used last, Open RASwitcher and Quit. Signed-in accounts, ended logins and hidden launchers are left out |
| `src/daily.rs` | The daily check, by the rules below |
| `src/update.rs` | Looks for a new release once a day while the window is open, downloads the installer, checks its signature, version and file name, starts it and ends the app. It does nothing while the app has administrator rights |
| `src/pictures.rs` | Loads pictures in the sizes of the window with rounded corners |
| `src/real.rs` | The launchers and the saved accounts of this PC, for the window. It loads missing pictures only with normal rights and for launchers that are shown. A picture that fails is tried again after the next start of the app |
| `src/demo.rs` | Made-up accounts for `--demo`, with pictures drawn in code. For the checks, builds with the feature `demo` also read four variables: `RASWITCHER_PAUSE` makes a switch wait 30 seconds while it writes the login, `RASWITCHER_DAYS` moves today's date forward by that many days with `--demo`, and with real accounts the daily check sees every end date that many days earlier, `RASWITCHER_UPDATE_URL` and `RASWITCHER_UPDATE_KEY` replace the address and the key for updates |
| `src/os/mod.rs` | The Windows parts that need no launcher, and `other.rs` in their place on Linux. It also reads whether animations are turned off in Windows |
| `src/os/pipe.rs` | The named pipe. It knows four messages: show, daily, renew with a code, quit. Every running copy holds it, also the daily one and one with administrator rights |
| `src/os/toast.rs` | The notification with picture, Renew and Later. In the example that Settings can show, Renew only opens the window |
| `src/os/task.rs` | Creates or removes the daily task, whichever fits the settings and the Steam accounts. The app calls it at every start with a window, and when one of these changes. The task runs at 12:00, 16:00 and 20:00, because Windows skips a start while the user is not signed in. If the PC was off, it runs later. When the check of that day is done, the app ends at once. No administrator rights, also on battery |
| `src/os/dialog.rs` | File dialogs for a picture, a launcher's program and TcNo's folder |
| `src/os/frame.rs` | Moves, resizes and snaps the window, because it has no title bar from Windows. Round corners on Windows 11 |
| `src/os/autostart.rs` | The registry entry for Start with Windows |
| `src/os/other.rs` | Empty versions of these parts, so that the window also runs on Linux with `--demo` |

The rules of the daily check. `steam/daily.rs` in `core` decides by them, and `src/daily.rs` asks it once a minute what to do:

1.  If neither the warning nor Renew automatically is on, or no Steam account is saved, the app removes the task and ends.
2.  If a job was interrupted, the app repairs that first. If this needs a question, it ends and leaves the question for the window.
3.  If the check of this day is done, it ends.
4.  With Renew automatically off, it shows one notification for all due logins and ends.
5.  With While you're away, it waits until the user is away and the PC is online. A check belongs to the day of its start, also after midnight. Then it renews every login that can be renewed, and the one that ends first comes first. If a try brings no new end date, it leaves that login alone for 7 days.
6.  If a login is due although Renew automatically is on, the notification appears as well, also with the warning turned off, and the app goes on trying.
7.  An automatic renewal never asks and never opens the window. A question or a problem, such as a running game or missing administrator rights, only means that the moment is wrong, and the app closes nothing. If Steam refuses a login, one notification says that this account needs a new sign-in.
8.  It ends when no login is left to renew, or after 23 hours. The next day's start goes on. Waiting is not a job, so the user can switch accounts in the meantime.
9.  A switch, Quit, or a key or mouse press ends an automatic renewal after the current account. If the user closes the window with "Quit completely", the app ends as after Quit, also while a check still waits. This day does not count as done, so the next start by the task goes on with it.
10. If Windows does not show a notification, for example right after the sign-in, the app tries again each minute, 10 times. Then the check goes on without it, and this day does not count as done.

#### 11. The window

*   **Step**: 1. `tray.slint` follows in step 2, `launchers.slint` in step 3, `known.slint` in step 5, `import.slint` and `stats.slint` in step 6
*   **Type / Scope**: Slint files in `crates/app/ui/`, drawn after the mockup. Where this document says nothing, the mockup decides how the window behaves. For example, the signed-in account cannot be removed, the last launcher cannot be turned off, and a click next to the label field keeps the typed text. Three things differ, by decisions of the owner. First, while a search hides the selected account, the first match that the user can switch to is selected, so Enter, F2 and the main button always mean an account that is visible. Without a match nothing is selected. When the search is cleared, the selection stays, or the account from before the search comes back if there was no match. Second, on the stats page the date in "154 switches since 3 October" shows the year when it is not the current year. Third, on the Add launcher page the switch of the last shown launcher is grey, because it cannot be turned off.
*   **Proposed Changes**:

| File in `crates/app/ui/` | What it shows |
| --- | --- |
| `app.slint` | The window with its own title bar: search, Update button, minimize, maximize, close. Below it the display, the launchers, the current page and the bar at the bottom |
| `theme.slint` | Colors, font sizes and animation times in one place. The times are 0 when animations are turned off in Windows |
| `parts.slint` | Button, switch, choice, slider, account row, bar for the days left, picture, and the small symbols of the mockup as paths |
| `state.slint` | The data and calls that the Rust code and the window share |
| `display.slint` | The black display: signed-in account, running job, question, editing label and picture |
| `sidebar.slint` | Launchers, Add launcher, Stats, Settings |
| `accounts.slint` | The account list with last use and days left. The arrow keys choose an account, Enter switches, F2 edits, and Esc cancels an edit or a question |
| `menu.slint` | The menu of an account and the list of installed games. It is drawn here, because the menu of Slint has its own look and no list that scrolls |
| `launchers.slint` | Launchers found on this PC, and the others with Choose program |
| `known.slint` | Microsoft accounts that Windows knows |
| `import.slint` | Accounts saved in TcNo, each with a check box |
| `settings.slint` | All settings. Each one appears in the step that makes it work |
| `stats.slint` | Switches per launcher and the most used accounts. Clear sets all numbers to 0. The switches of a removed account stay in the total of its launcher |
| `tray.slint` | The icon next to the clock and its menu |

#### 12. Files the app contains, and its test

*   **Step**: 1. The icons of the other launchers follow in steps 3 and 5, `update.pub` and `update-spare.pub` in step 7
*   **Type / Scope**: fonts, icons, key and window test in `crates/app/`
*   **Proposed Changes**:

| File in `crates/app/` | What it is |
| --- | --- |
| `assets/fonts/Archivo-450.ttf`, `Archivo-550.ttf`, `Archivo-600.ttf`, `Archivo-640.ttf`, `Doto-900.ttf` | The two fonts of the mockup in the weights it uses. Doto's full stop looks like a comma, so it is left out and another font draws it |
| `assets/fonts/Archivo-OFL.txt`, `assets/fonts/Doto-OFL.txt` | Their licenses |
| `assets/launchers/*.svg` | 29 icons. Steam, Epic Games, Riot Games, Xbox and Microsoft Store come from Simple Icons, as in the mockup, and 24 come from TcNo. The file has the shown name of the launcher in lower case, with hyphens for spaces and without dots and colons, for example `battlenet.svg`. Both Epic recipes use `epic-games.svg` |
| `assets/raswitcher.svg`, `assets/raswitcher.ico` | The app's icon: the two arrows from the notification in the mockup |
| `assets/update.pub`, `assets/update-spare.pub` | The two public keys that check updates |
| `tests/window.rs` | Operates the window without a screen: every action of the mockup, once by mouse and once by keyboard, and a name for Narrator on every control. With the window closed, no part of the app may ask for a connection |

#### 13. Installer

*   **Step**: 4. `sign.sh`, `test.ps1` and `TESTS.md` follow in step 7
*   **Type / Scope**: Inno Setup script and a shell script for the owner
*   **Proposed Changes**:

| File | What it does |
| --- | --- |
| `installer/raswitcher.iss` | Installs without administrator rights, adds the Start menu entry with the app ID and lets Windows open links of the type `raswitcher:` with `raswitcher.exe --link "%1"`. Before an update it runs `raswitcher.exe --quit` and waits, afterwards it opens the app again. Uninstalling runs `raswitcher.exe --uninstall`, then asks whether to delete the saved accounts, and No is the default. The ID files in the folders of the 11 launchers stay, because they hold only a random number |
| `installer/sign.sh` | The owner runs it on their own PC. It downloads the installer from the draft release, compares its SHA-256 with the one the build printed, signs it with version and file name, and uploads the signature. The key stays on that PC, and the owner keeps a backup. The spare key is kept somewhere else and is used only if the first one is lost or stolen |
| `installer/check-release.sh`, `installer/check-program.sh` | They stop a release whose tag is not the version in `Cargo.toml`, or whose program lacks one of the two real keys, reads variables for tests, accepts a key of the tests or needs a Visual C++ package |
| `installer/scripts-test.sh` | Tests the three scripts with made-up keys and a made-up GitHub |
| `installer/test.ps1`, `installer/TESTS.md` | The checks on a Windows PC for the finished version, as a script and as a list to read. The workflow Programs (`programs.yml`) puts both, together with the installers for the tests, into the file `RASwitcher-test` of its run. They are neither in the public release nor in the installer. The script checks alone what it can: start time, RAM and CPU time, icon, installing and uninstalling, the keys that Windows protects, and which launchers it finds. For the rest it says what to do and asks whether it worked. It asks before each switch of a real account, and reminds afterwards to switch back to the earlier account. It starts the uninstaller with `/SILENT`, because this never asks about the saved accounts and always keeps them. It writes `RASwitcher-test-results.txt` next to itself, with the version of Windows and one line per check, and without names, mail addresses, IDs or folder names |

**The files of a release.** A release has the tag `v1.2.3`, the installer `RASwitcher-1.2.3-setup.exe` and its signature `RASwitcher-1.2.3-setup.exe.minisig`. The app reads the newest release from `https://api.github.com/repos/Rockeyxx/rust-account-switcher/releases/latest` and takes the version from `tag_name` and both addresses from `assets`. The signature also covers the text `version:1.2.3 file:RASwitcher-1.2.3-setup.exe`. The app starts the installer only if the signature fits one of its two keys, this text names the version and the file, and the version is higher than its own, number by number. Downloads may come only from `github.com` and `*.githubusercontent.com`. In tests, `RASWITCHER_UPDATE_URL` replaces the first address and answers in the same form. The folder `Update` is emptied at every start.

### Verification Plan

*   **Compilation/Build**: `cargo build --workspace --locked` on Windows and Linux without warnings
*   **Unit Tests**: `cargo test --workspace --locked` on both. For ported files, `port/README.md` lists the commands of rust-anything. Its result must be zero differences to Go before the intended differences in part 2 are made
*   **Static Analysis & Linting**: `cargo fmt --all --check` and `cargo deny check`, and `cargo clippy --workspace --all-targets --locked -- -D warnings` on Linux and Windows, because Linux never sees the files for Windows. On the Linux PC, `--target x86_64-pc-windows-gnu` checks them as well
*   **Test Coverage Requirement**: at least 85% of the lines in `raswitcher-core` without `src/os/windows/`, measured on Windows with `cargo llvm-cov --package raswitcher-core --ignore-filename-regex "os.windows" --fail-under-lines 85`
*   **E2E/Integration**: the checks below on a Windows PC, whenever it is on. `docs/testing-on-windows.md` records the results

1.  **Steam.** Ten switches in a row between two accounts. Steam's log names the right account every time. One more switch while a game runs, and one while Steam runs as administrator. After that one, Steam runs with normal rights.
2.  **Crash.** A demo build with `RASWITCHER_PAUSE` waits while it writes the login, and `raswitcher.exe` is ended in Task Manager in that time. The next start puts the previous account back. This check is repeated in step 3 with Epic Games and in step 5 with the Xbox app and the Store.
3.  **Each launcher.** With Microsoft Defender on: add an account, switch there and back, set a label, remove the account. After each switch the launcher's own window shows the right account and asks for no password. The size of its login is written down.
4.  **Login warning.** Without the warning and Renew automatically, there is no daily task. The warning is turned on in Settings. With the window closed, the daily task shows the notification for a login that is due. A demo build with `RASWITCHER_DAYS` makes one due. Later makes the notification come back the next day. A Renew link that was used before only opens the window. Renew opens Steam as that account and goes back to the earlier one. With While you're away on, the PC is locked and left alone, and the same happens by itself. The new end date is checked on a login with fewer than 60 days left. If none exists at that time, this part is checked as soon as there is one, and before the first release.
5.  **Xbox app and Store.** Five switches in each direction for both. The other account is on the screen within 10 seconds. After the last switch, the other of the two apps is opened once more, and only then its registry values are compared with the ones before.
6.  **Import.** One real account from each TcNo version switches without a new sign-in, and every file in TcNo's folder is unchanged.
7.  **Update.** A good update installs itself and keeps all accounts, and so does one signed with the spare key. An installer with a wrong signature, an older version and a changed file are refused.
8.  **Install and uninstall.** Both work in a Windows account without administrator rights. After uninstalling, the daily task, the entry for Start with Windows, the link type and the Start menu entry are gone.
9.  **Window.** Every action with the keyboard only, Narrator, display scales from 100% to 200%, snapping to a screen edge, and animations turned off in Windows. On Windows 11, and on Windows 10 in a virtual machine. The owner compares every page with the mockup.
10. **Speed and RAM.** The app's own part of a Steam switch is below 1 second in ten switches. It is the total time minus the time Steam needs to close, start and log on, which the log shows. `tests/speed.rs` checks the same with 30 accounts. With the 30 accounts of `--demo` and its window open, Task Manager shows less than 30 MB for the app. In 5 minutes in which nobody uses the PC, the app's CPU time grows by less than 0.1 seconds. The highest RAM value during a switch is written down.

*Drafted with EGM*
