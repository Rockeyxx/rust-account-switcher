# Tests on a Windows PC

GitHub builds and tests every pull request on Windows. The checks here need real launchers and accounts, so somebody runs them by hand on a Windows PC. Nobody has to test after each step, and the work never waits for these tests. `installer/test.ps1` leads through them and writes the results into a file next to the program (step 7 of the design). It ran for the first time on 23 December 2026, with version 0.1.0. The table of the numbered checks has the results. What was corrected after that has to be tried once more, and stands at the end of the first table.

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
| Add launcher page: all launchers with their icons (29, and Oculus only if the old program is there without Meta Horizon Link), switches for found launchers, the last shown launcher disabled, Choose program for missing launchers, and scrolling in the smallest window, with keyboard and Narrator | 2026-12-23 | the same |
| Microsoft accounts page (Microsoft Store only): known accounts with Already here or Add, Cancel, Sign in to another account, and long, Arabic and emoji addresses, with keyboard and Narrator | 2026-12-23 | the same |
| Import from TcNo page: check boxes, accounts that are Already here or Need a new sign-in, the number on the Import button, Cancel, the message after copying and after an error, and long, Arabic and emoji names, with keyboard and Narrator | 2026-12-23 | the same |
| Animations turned off in Windows: the dots and bars jump to their new state | 2026-12-22 | the same |
| RAM and CPU time of the open window in Task Manager, as in check 10 | 2026-12-22 | the same |
| Started as administrator, RASwitcher starts a launcher, and Task Manager shows the launcher as not elevated (column Elevated). The same with a hidden start | 2026-12-23 | an account with the usual administrator question |
| The same while Explorer is ended. The launcher must not start at all | 2026-12-23 | the same |
| RASwitcher runs normally and the launcher runs as administrator: closing it stops with the question for administrator rights, and nothing was closed | 2026-12-23 | the same |
| Starting a program that needs administrator rights: Yes starts it, and No shows that the user refused | 2026-12-23 | the same |
| Restart as administrator from an account without administrator rights, with the password of another account. The launcher then starts for the user of the desktop, or not at all while Explorer is ended | 2026-12-23 | a second Windows account |
| Another signed-in user has the launcher open. It stays open, and RASwitcher says so. While RASwitcher does a job there, it says here that it is busy | 2026-12-23 | a second Windows account |
| A locked screen, a full-screen game and a borderless game are noticed, and a maximized window is not one | 2026-12-23 | a game |
| Discord and Spotify close from their window and from the icon next to the clock, each with the login still there afterwards, also while another window is in front | 2026-12-23 | both launchers |
| Steam and other launchers with only an icon next to the clock close by themselves within 5 seconds | 2026-12-23 | the launchers |
| Ending RASwitcher in Task Manager with `End process tree` leaves the launcher open | 2026-12-23 | any launcher |
| The PC does not go to sleep during a job, and does again afterwards. `powercfg /requests` shows it | 2026-12-23 | nothing more |
| Opening the Xbox app and Spotify from the Microsoft Store. RASwitcher knows their running programs as Store packages | 2026-12-23 | both apps |
| `GamingServices` stops and starts with administrator rights. Without them RASwitcher asks for them | 2026-12-23 | the Xbox app |
| Credentials of Epic Games and others are there again after a switch, in both forms of their name | 2026-12-23 | the launchers |
| Loading a file over https from a real server, also behind a proxy, and the message without internet | 2026-12-23 | internet |
| The Riot Client answers RASwitcher while it runs | 2026-12-23 | the Riot Client |
| Check 8: install and uninstall in a Windows account without administrator rights (no UAC prompt, nothing written outside the user's folders and `HKCU`) | 2026-12-22 | `raswitcher-installer` from the PR's checks, and a standard Windows account |
| Check 8: update while the real `raswitcher.exe` runs (`--quit`, wait up to 3 minutes, relaunch after install; busy message if it does not stop) | 2026-12-22 | the same |
| Check 8: uninstall removes the daily task and the entry for Start with Windows (`--uninstall`) | 2026-12-22 | the same, after the warning is turned on in Settings |
| Check 8: clicking a `raswitcher:` link opens the installed app, and Windows shows notifications under the Start menu entry's app ID `Rockeyxx.RASwitcher` | 2026-12-22 | `raswitcher-installer`, once notifications exist |
| Check 4: how the notification looks with one login, several logins, an unknown end date and a refused login, with the picture, and with `<`, `&`, quotes, emoji, Arabic and a long mail address in a name. A new notification replaces the old one | 2026-12-23 | `raswitcher-installer`, with the warning turned on |
| Check 4: Renew, a click on the notification and Later, each with the app open and closed. In the example of Settings, Renew only opens the window | 2026-12-23 | the same |
| Check 4: after a new installation there is no daily task. It is there after the warning is turned on in Settings, and gone after it is turned off | 2026-12-23 | `raswitcher-installer`, Steam with an account |
| Check 4: with the warning turned on, the daily task starts at 12:00, 16:00 and 20:00. It also starts later if the PC was off at 12:00, with a locked screen, on battery, and in a Windows account without administrator rights | 2026-12-23 | the same, and a standard Windows account |
| The first start on a PC with real launchers: every installed launcher is found, and the window is there within 2 seconds. GitHub's machine needs 0.2 to 0.4 seconds with 300 shortcuts in the Start menu | 2026-12-23 | the finished `raswitcher.exe` and the launchers |
| Coming back to the window while a launcher runs: the signed-in account is right, and the window does not stop for a moment | 2026-12-23 | the same |
| Both Epic Games launchers at the same time: a switch in one leaves the other one open. Where is the `EpicWebHelper.exe` of each? | 2026-12-23 | both launchers |
| The question for administrator rights stays open for almost 2 minutes, then Yes. The job is too old by then and is not done, the app starts normally, and the login is as before | 2026-12-23 | a launcher that runs as administrator |
| The dialogs for a picture and for a launcher's program: open, choose, cancel, and the window goes on working behind them | 2026-12-23 | the finished `raswitcher.exe`. Wine has no screen in the sandbox |
| The icon next to the clock: its menu with the 5 accounts used last, long and Arabic names and an `&` in a name, light and dark taskbar, a click that opens the window, a switch without the window, and the icon coming back after Explorer was restarted | 2026-12-23 | the same |
| Start the program twice: the window of the first copy comes to the front, also when it was minimized, hidden, or runs as administrator | 2026-12-23 | the same |
| Close the window with a second screen, unplug that screen, and open the window again. It has to be within reach | 2026-12-23 | the same, and a second screen |
| Start with Windows on and off, also after it was turned off in Task Manager. After a new sign-in only the icon is there | 2026-12-23 | the same |
| A launcher that runs as administrator: the question, Yes, the UAC prompt, the switch, and after that a normal copy with an icon. The same with No in the UAC prompt, and with the password of another Windows user, which must change nothing | 2026-12-23 | the same, and a second Windows account with administrator rights |
| `raswitcher.exe --quit` during a switch: it ends only after the switch, and no login is lost | 2026-12-23 | the same |
| An empty value in the real registry comes back empty after a switch, and one that did not exist is gone | 2026-12-22 | the finished `raswitcher.exe`, and a launcher with its login in the registry, such as Albion Online |
| The names and pictures from the real files of EA, GeForce NOW, Rockstar, Ubisoft, Battle.net and Discord. The tests use made-up files | 2026-12-22 | these launchers with an account |
| Steam: the lines in `logs\bootstrap_log.txt` when an update begins and ends, also when it fails, and when Steam loads one in the background while it runs. The app waits while the last of these lines says that an update runs, so a missing end would let it wait until Cancel. How long is Steam away when it starts itself again for the update? The app counts it as closed after 5 seconds | 2026-12-22 | Steam, and an update of it |
| Steam: the lines in `logs\connection_log.txt` for a logon, a refused login, a sign-in with a password and one without "Remember me". Is an end date logged for the last two? Is a full log named `connection_log.previous.txt`? | 2026-12-22 | two accounts |
| Steam: does `local.vdf` have an entry for an account without "Remember me"? If not, the app offers only a new sign-in for it | 2026-12-22 | the same |
| Steam: the marks `MostRecent` and `AutoLogin` in `loginusers.vdf` after a switch, after a sign-in and after signing out in Steam's own window. The app has to show the right account each time | 2026-12-22 | the same |
| Steam: add an account, press Cancel, and remove one while Steam is closed and while it runs. The removed one must not come back after Steam's next start | 2026-12-22 | the same, and an account that may be signed out |
| Steam: which programs still run after `steam.exe -shutdown`, how long it takes, and whether one is missing in the list of the app, such as `gameoverlayui64.exe`. No window may appear for the command itself | 2026-12-22 | Steam |
| Steam: ends it by itself right after a start that follows a switch? The app starts it a second time then, but only once | 2026-12-22 | Steam |
| Steam: the pictures in `config\avatarcache` have the name `<Steam ID>.png` | 2026-12-22 | Steam |
| Each of the 27 launchers as in check 3: save an account, add a second one, switch there and back, remove one. The files are only made up in `crates/core/tests/recipes.rs`, so a real launcher has to show that it accepts its login again. The next table says what else to look at | 2026-12-23 | The finished version, the launcher, and two accounts for it. No launcher may be signed out without the owner's word |
| Closing each launcher the way its recipe says, and that none of its programs keeps a file of the login open afterwards | 2026-12-23 | the same |
| Names of the services in the table below. The app finds the service by its program in the registry | 2026-12-23 | the same, once as a normal user and once as administrator |
| Check 5: the Xbox app and the Store, each switched both ways. After each switch the account of the other one is the same, also after opening it again, and an open Xbox app is open again after a switch in the Store | 2026-12-23 | the finished `raswitcher.exe`, and two Microsoft accounts |
| Adding a second Store account by hand while the Xbox app is open: it closes, opens again and keeps its account | 2026-12-23 | the same |
| RASwitcher ended in Task Manager in the middle of a switch in the Store, then started again: both accounts are right | 2026-12-23 | the same |
| Changing the account in the Xbox app's own window: does the Store's account change? And the other way round? | 2026-12-23 | the same |
| What a restart of the service `GamingServices` does to a running Xbox game and to a running installation. Ask the owner first | 2026-12-23 | an Xbox game |
| How a running installation of an Xbox game can be noticed from outside | 2026-12-23 | an Xbox game |
| The names of the programs in the packages of the Xbox app and the Store, and whether one of them runs as administrator. An open Store must not count as a running game | 2026-12-23 | Both apps open |
| One real account from TcNo 4: note the hashes and times of all files in TcNo's folder, import the account, switch to it and back. There is no new sign-in, and every hash and time is as before | 2026-12-23 | TcNo 4 with a second account of a launcher |
| The same with a folder of the C# version | 2026-12-23 | the last C# version of TcNo |
| Import while TcNo's window is open: the accounts come, and TcNo works as before | 2026-12-23 | TcNo 4 |
| Import a large login, such as one of Discord: the window can be moved during the copy, and the seconds go on | 2026-12-23 | TcNo 4 with a Discord account |
| "Choose folder" opens the dialog of Windows above the window, and the folder of a portable TcNo works | 2026-12-23 | TcNo 4 without its installer |
| Turn on the encryption of saved accounts in TcNo and open the page, then turn it off, open the page again and import: first the page says that TcNo has encrypted its accounts, and after the import it reminds of the encryption | 2026-12-23 | TcNo 4 |
| Import from a folder of the C# version, with a picture that you chose for an Epic Games or Battle.net account, one account without a picture, and one of GOG Galaxy or Discord: the chosen picture comes along, the account without one shows its first letter, and the picture of the launcher is there at once | 2026-12-23 | the last C# version of TcNo |
| Steam: renew a login with fewer than 60 days left. The entry in `local.vdf` changes within 60 seconds after the logon, and the second start logs a new date. The earlier account is signed in again, without Steam's window | 2026-12-23 | Steam, and a login with fewer than 60 days left |
| Steam: the same with a login that has 60 days or more. Does its entry in `local.vdf` change as well? The app must not count that as a renewal | 2026-12-23 | Steam |
| Steam: the same with a locked screen. If Steam does not renew it then, While you're away needs an unlocked screen | 2026-12-23 | a login with fewer than 60 days left |
| Steam: does `steam.exe -silent` stay without a window when the login is refused? | 2026-12-23 | an account that may be signed out |
| Check 4, the notification: turn the warning on in Settings, set the variable `RASWITCHER_DAYS` for the Windows user (for example 190) and start the daily task with a demo build. The notification names the login. Later: it comes back the next day. Its Renew opens Steam as that account and goes back. A second click on an old notification only opens the window | 2026-12-23 | Steam with two accounts, a demo build that is installed |
| Check 4, While you're away: turn it on in Settings, start the daily task and lock the PC. The renewal begins within a minute, and the earlier account is signed in again. The same with an unlocked screen after 5 minutes without input | 2026-12-23 | Steam, a login with fewer than 60 days left |
| Daily check: come back during an automatic renewal. It ends after the current account, and the earlier one is signed in again | 2026-12-23 | the same |
| Daily check right after the sign-in to Windows, with the warning turned on: does the notification appear at the first try? Otherwise `show_notification` is in the log, and it comes up to 10 minutes later | 2026-12-23 | Steam, a login that is due |
| Daily check: two notifications (a warning and "needs a new sign-in") stay next to each other in the notification center | 2026-12-23 | a login that Steam refuses |
| Settings, "Show an example" with the warning turned on: the notification appears, and its button only opens the window | 2026-12-23 | Steam |
| Renew from the notification while Steam runs as administrator: after the question, the renewal runs in the copy with administrator rights, and Steam runs with normal rights afterwards | 2026-12-23 | Steam as administrator |
| Pictures of the accounts of Riot Games, Ubisoft Connect, Discord and Rockstar: they appear a few seconds after the window opens, and stay after a restart without internet | 2026-12-23 | Accounts with a picture |
| Pictures of the accounts of GOG Galaxy and Origin appear after a switch | 2026-12-23 | the same |
| A picture that is just loading when the window closes: the open connection ends after 10 seconds at the latest, and no new one follows | 2026-12-23 | A slow connection, and Resource Monitor |
| Check 7: an installed test build updates itself from a server on the same PC and keeps all accounts, also with the spare key. The app ends by itself, opens again and shows "RASwitcher is now version ...". A wrong signature, an older version and a changed file are refused | 2026-12-23 | A demo build with `RASWITCHER_UPDATE_URL` and `RASWITCHER_UPDATE_KEY` |
| An update with Microsoft Defender on: it does not block the start of the installer, and the short scan of the new file does not stop the update | 2026-12-23 | the same |
| An update that cannot finish, such as with a program file that is locked: the installer shows its message, although it runs without a window | 2026-12-23 | the same |
| Ending RASwitcher in Task Manager while the installer waits: the installer goes on | 2026-12-23 | the same |
| The Update button appears when the window opens, without a click, and again a day later when the user comes back to a window that stayed open | 2026-12-23 | the same |
| Looking for a version and downloading from the real GitHub, with its redirect to `githubusercontent.com` | 2026-12-23 | The first public release |
| A Store switch with the Xbox app open, three times in a row. Each one ends well, and the Xbox app opens again with its profile | 2026-12-23 | two Microsoft accounts |
| A Store switch and an Xbox switch right after the Xbox app was closed by hand, while its `RuntimeBroker.exe` still runs. The Xbox app stays closed, and the `RuntimeBroker.exe` of another app keeps its ID | 2026-12-23 | the same |
| Steam was started from the library of the Xbox app: an Xbox switch leaves it open | 2026-12-23 | the same, and Steam |
| Add an Xbox account: RASwitcher closes the Xbox app and signs it out, and the Xbox app asks for a sign-in. After it, the display says that the Xbox app is loading the account, for at most about 5 seconds. If the row shows a mail address and no gamertag, it changes when the window gets the focus again | 2026-12-23 | the same |
| The same with Cancel instead of the sign-in, and once with a restart of the PC while the Xbox app asks for it. The earlier account comes back without a password, after the restart when RASwitcher starts. The account of the Store stays the same | 2026-12-23 | the same |
| Add a Store account while somebody is signed in to the Xbox app: step 3 says that RASwitcher keeps the Xbox account signed in, and that is true | 2026-12-23 | the same |
| OBS Studio: two switches. It closes in about 1 second and does not say "Crash Detected" at its next start. The same with its update window open | 2026-12-23 | OBS Studio |
| GOG Galaxy, EA app, Ubisoft Connect or Rockstar, which only hide their window at the X: they still close, at most 2 seconds later than before | 2026-12-23 | one of them |
| Wallpaper Engine runs and no game does: `reg query HKCU\Software\Valve\Steam /v RunningAppID` shows 0x696f0. A switch of Discord asks nothing, and a switch of Steam names Wallpaper Engine | 2026-12-23 | Wallpaper Engine |
| Renew a login that has more than 60 days: the display says that it did not need a renewal, and until when it lasts | 2026-12-23 | Steam |
| Narrator can press the buttons on the left, and says "Open" at the current page | 2026-12-23 | `raswitcher.exe --demo` |
| Menu: switch as Invisible, Away and Online. Do friends see exactly this, and never Online for a moment? Does `localconfig.vdf` keep the value after Steam has started, and which entry counts if there are several? | 2026-12-23 | two Steam accounts, one is a friend of the other |
| Menu: the same with an account that has no `localconfig.vdf` or no entry for the status yet, and with one that has "Sign in to friends when Steam starts" turned off | 2026-12-23 | the same |
| Menu: switch in offline mode. Does Steam start offline without a question? Is it online again after the next normal switch? What do `ActiveUser` in the registry and `connection_log.txt` show meanwhile? | 2026-12-23 | two accounts |
| Menu: switch in offline mode to an account without "Remember me" | 2026-12-23 | the same |
| Menu: switch and start a game. Does the game start with the new account right after the logon, or does Steam drop the command? Are all installed games in the list, also from a second drive? | 2026-12-23 | an installed game |
| Menu: right-click, the Menu key and Shift+F10, letters in the list of games, the copied link and Steam ID, and what a screen reader says | 2026-12-23 | `raswitcher.exe --demo` |

What to look at in each launcher, besides check 3:

| Launcher | What to try |
| --- | --- |
| Albion Online | Only registry values. The second account has never had the name in `login.accountname` |
| Arena Breakout: Infinite, Delta Force | The version from the website and the one from Steam, because both share one saved `intl_auth.txt`. Whether the folder `launcher\Cache\TSF4G2` is below the folder with the program or beside it. The recipe is TcNo's, and with the usual path it leads to `launcher\launcher` |
| Battle.net | Add an account and cancel it: the browser is still signed in. After a switch only the first mail address is in the list |
| Discord, Discord Canary, Discord PTB | Closing with the keys while a game runs, and while none runs. The ID is found after an update of Discord |
| EA app | The service `EABackgroundService.exe`. The files in `%ProgramData%` when another Windows user has the app open |
| Epic Games Launcher (new) | The credential and the three files together. A switch, a cancelled new account, and a switch while the PC is without internet |
| Epic Games Launcher (old) | It is found next to the new one, and each switch changes only its own accounts |
| Escape from Tarkov | A switch without the game installed is enough |
| GOG Galaxy | The service `GalaxyClientService.exe`, and the files in `%ProgramData%` |
| GeForce NOW | The program `GeForceNOWContainer.exe` ends too |
| Jagex Launcher | The file in `Microsoft\Credentials` is encrypted by Windows. The login has to work after it was away |
| Magic: The Gathering Arena | The launcher starts the game. Only the game counts as open |
| Meta Horizon Link, Oculus | The service `OVRService` stops and starts again. A headset that is connected. With both programs or only the new one, Oculus does not appear anywhere. The Start menu entry "Meta Quest Link" leads to `Client.exe` for the new program and to `OculusClient.exe` for the old one |
| OBS Studio | Scenes and profiles come back. A new account begins with the scenes that are there |
| Origin | The service `OriginWebHelperService.exe`, if Origin still starts at all |
| PS Remote Play | Signing out inside the program, then a switch: the saved login stays |
| Riot Client | With League of Legends and with VALORANT, whose service Vanguard keeps running. Both settings files, if both exist |
| Roblox | The player and the app. After an update the folder in `Versions` has another name |
| Rockstar Games Launcher | The mail address is found in the browser cache. The service `RockstarService.exe` |
| Spotify | Only the version from the Microsoft Store. Closing with the keys while a game runs |
| Telegram Desktop | Two accounts inside of one Telegram, and a folder of the user's own choice |
| Ubisoft Connect | Closing the window ends the program afterwards. The service `UplayService.exe`. Rainbow Six Siege shows the right account |
| WhatsApp | The version from the Microsoft Store. The chats of the other account are not shown |

## Results of the numbered checks

| Check | Built in step | Date | Windows | Result |
| --- | --- | --- | --- | --- |
| 1. Steam | 2 | 2026-12-23 | 11 | Not complete. Two switches took 3.3 and 3.6 seconds, and a cancelled new account put the earlier one back. No login with fewer than 60 days was there for a renewal |
| 2. Crash | 2, again in 3 and 5 | 2026-12-23 | 11 | Not complete. RASwitcher was ended in the middle of a Steam switch, and its next start put the earlier account back |
| 3. Each launcher | 3 | 2026-12-23 | 11 | Not complete. OBS Studio was switched three times with all scenes and profiles. RASwitcher ended it by force each time, which is corrected |
| 4. Login warning | 4 | 2026-12-23 | 11 | Not complete. The daily task and the notification appeared, and the link of its button opened Steam and went back. Nobody pressed the button itself |
| 5. Xbox app and Store | 5 | 2026-12-23 | 11 | Not passed. Adding an Xbox account worked, and so did the second try of an Xbox switch. Its first try and three switches of the Store stopped with "did not close", which is corrected. Signing the Xbox app out through the registry, and back in without a password, worked twice out of twice |
| 6. Import | 6 | 2026-12-23 | 11 | Not tested, because TcNo had no saved accounts on that PC. Its files were unchanged |
| 7. Update | 7 | 2026-12-23 | 11 | Not complete. A damaged installer was refused, and a good one installed itself in 3.6 seconds with all accounts kept |
| 8. Install and uninstall | 4 | 2026-12-23 | 11 | Not complete. Installing, uninstalling and installing again worked, and the accounts stayed. A Windows account without administrator rights waits |
| 9. Window | 2, again in every step that adds a page | 2026-12-22 | 11 | Not complete. With the demo, moving, resizing, snapping and maximizing work. The rest of the check waits in the table above |
| 10. Speed and RAM | 2 | 2026-12-23 | 11 | Not passed. The app's own part of a Steam switch was 0.1 seconds, and the RAM was below the limit. The CPU time was 3.8 seconds in 5 minutes, perhaps because somebody used the PC. The script now counts only minutes without input |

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
| Steam | the owner's PC | 2026-12-23 | 0.1.0 |
| OBS Studio | the owner's PC | 2026-12-23 | 0.1.0 |
