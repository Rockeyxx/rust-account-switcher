# RASwitcher

RASwitcher switches between saved accounts in game launchers such as Steam, Epic Games and Riot, without typing a password each time. It is a native Windows app without a browser inside, so it needs little RAM.

<p align="center"><img src="docs/images/accounts.png" width="640" alt="The window of RASwitcher with 7 made-up Steam accounts, when each was used last, and how many days its login lasts"></p>

The first version for Windows is 0.1.0. The automatic tests switch all 30 launchers with made-up accounts. With real accounts, only Steam, OBS Studio, the Xbox app and the Microsoft Store have been tried so far, and [a list](docs/testing-on-windows.md#launchers-and-who-tested-them) says when. If another launcher does not switch correctly, please open an issue.

## What it does

- Switches accounts in Steam and 27 other launchers: Albion Online, Arena Breakout: Infinite, Battle.net, Delta Force, Discord (also Canary and PTB), EA app, Epic Games (also the older launcher), Escape from Tarkov, GeForce NOW, GOG Galaxy, Jagex, Magic Arena, Meta Horizon Link, OBS Studio, Oculus, Origin, PS Remote Play, Riot Games, Roblox, Rockstar, Spotify, Telegram Desktop, Ubisoft Connect and WhatsApp.
- Switches the profile in the Xbox app. The Microsoft Store account stays as it is.
- Switches the account in the Microsoft Store, which holds the bought games and Game Pass. The Xbox profile stays as it is.
- Shows how many days each saved Steam login has left, and can renew it before it ends.
- Starts a Steam account as invisible, in offline mode or with a game, from the menu that a right-click opens.
- Gives each account your own name and picture, and switches from the icon next to the clock.
- Counts your switches. The numbers stay on your PC, and you can turn this off.
- Imports the accounts saved in TcNo Account Switcher.

<p align="center"><img src="docs/images/switch.png" width="380" alt="A switch to another account, with a bar for the progress and the seconds since it began"> <img src="docs/images/settings.png" width="380" alt="The settings, with a slider for how many days before the end of a login a warning comes"></p>

It runs on Windows 10 version 22H2 and Windows 11.

## How to install

1. Download `RASwitcher-<version>-setup.exe` from [the newest release](https://github.com/Rockeyxx/rust-account-switcher/releases/latest).
2. Open the file. It needs no administrator rights. If Windows warns you, [this part](#windows-may-call-it-dangerous) explains why.
3. Choose a launcher in RASwitcher and press **Add account** for each further account. The account that is signed in now is saved first.

**Updates:** while its window is open, RASwitcher asks GitHub at most once a day for a newer version. If there is one, a button such as **Update to 0.2.0** appears. When you press it, the app downloads the installer, checks its signature and installs it. Your accounts stay.

**Uninstall:** remove RASwitcher in the Windows settings under Apps. It asks whether to delete your saved accounts too. If you choose No, they are there again after the next installation.

## Compared with TcNo Account Switcher

RASwitcher uses the switching logic of [TcNo Account Switcher](https://github.com/TCNOco/TcNo-Acc-Switcher) v4.0.10 and supports the same 28 launchers. This compares it with that version.

Only RASwitcher has:

- Account switching in the Xbox app and in the Microsoft Store.
- The days that a Steam login has left. You can renew it with a button, get a warning before it ends, or let the app renew it while you are away. The warning and the automatic renewal are off until you turn them on.
- A way back in every launcher. If the login cannot be exchanged, or the app is ended in the middle of a switch, the account from before is put back. After a failed exchange, TcNo does this only in Epic Games.
- Saving an account that it does not know yet before it switches away from it. TcNo does not save such an account.
- Encryption of the saved logins from the start and without a password. In TcNo you turn it on yourself, and it needs a password for the app.
- A window without a browser inside. TcNo draws its window with WebView2, the browser part of Windows.

Only TcNo has:

- A Steam Guard authenticator, with login codes and confirmations.
- Steam's website signed in as a saved account, trade links, and the VAC and ban status.
- Game statistics, the rank and the cooldown in Counter-Strike 2, and a server picker for some games.
- Desktop icons that switch to an account or start a game with it, a command line, and links for other programs.
- Tags, notes and your own order of the accounts.
- Themes, own backgrounds and 38 language files. RASwitcher has one look and speaks only English.
- A streamer mode that hides names and IDs.
- Start options for a launcher, starting it as administrator, and launchers that you describe yourself.
- Copies of game settings, and tools that clean the login history.
- A password for the app, and a portable version without an installer.
- More Steam statuses, such as Busy and Snooze. RASwitcher has Online, Away and Invisible.
- Discord status and control with a gamepad.
- Experimental builds for Linux and macOS.

Ten of these are planned for updates after version 1: themes, the languages that TcNo has (translated by AI at first), tags, notes, your own order of the accounts, a streamer mode, desktop icons, a command line, start options for a launcher, and launchers that you describe yourself.

## Linux

The Linux version comes after the release for Windows. It has no date yet.

Most of the code is written on Linux and already tested there. Finding, closing and starting the launchers on Linux is still missing. The Linux version will begin with what TcNo can switch there: Steam, Discord and OBS Studio. The Xbox app and the Microsoft Store exist only on Windows, so they will not be part of it.

## Your data

Everything is on your PC, in `%LocalAppData%\RASwitcher`. The saved logins there are encrypted, and only your Windows account on this PC can open them.

- Anybody who can use your Windows account can also open the saved logins. Lock the screen when you leave the PC.
- After Windows is reinstalled, the saved logins cannot be opened any more. You sign in to each launcher once and save it again.
- To get an account back without RASwitcher, open the launcher and sign in there. RASwitcher never locks an account.

[`SECURITY.md`](SECURITY.md) lists what the app reads, writes and deletes, and which servers it contacts.

## Windows may call it dangerous

Windows or an antivirus program can warn you about RASwitcher, or even call it malicious and remove it. There are two reasons:

- **It is not signed with a certificate that Windows knows.** So Windows can show "Windows protected your PC" when you open the installer. Click **More info**, then **Run anyway**. On some Windows 11 PCs, Smart App Control is on and can block the app without such a button.
- **It copies saved logins.** That is how it switches accounts, and programs that steal logins do the same thing. RASwitcher keeps the copies on your PC, encrypted, and sends them nowhere. It never sees a password. You can check this in the code.

Download RASwitcher only from [the releases of this repository](https://github.com/Rockeyxx/rust-account-switcher/releases). Leave your antivirus program on. If it blocks the app, please open an issue with the name that it gives to the problem.

## Limits

- The app never sees a password and cannot get around a sign-in or a two-factor code.
- A login ends when you change the password or sign out all devices. No switcher can prevent that.
- 11 launchers do not show who is signed in: Arena Breakout: Infinite, Delta Force, GeForce NOW, Jagex, Meta Horizon Link, OBS Studio, Oculus, Origin, PS Remote Play, Telegram Desktop and WhatsApp. Change accounts there only through RASwitcher. If you sign in with another account inside such a launcher, the next switch saves it under the wrong name.
- The Xbox app and the Microsoft Store are two separate launchers with their own accounts. But if the Xbox app or its icon next to the clock is open during a switch in the Store, it closes and opens again with its window. Windows can sign it out otherwise.
- Use either RASwitcher or TcNo Account Switcher for a launcher. A launcher can replace a login, and the copy in the other app then stops working.

## Build it

You need [Rust](https://rustup.rs). The right version is installed by itself, because `rust-toolchain.toml` names it.

```bash
cargo build --workspace --locked
cargo test --workspace --locked
```

To build the Windows installer, also install [`cargo-about`](https://github.com/EmbarkStudios/cargo-about) 0.9.3 and [Inno Setup](https://jrsoftware.org/isinfo.php) 7.1.1:

```powershell
$version = (Select-String -Path Cargo.toml -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
cargo build --release --package raswitcher --locked
cargo about generate about.hbs --locked --manifest-path crates/app/Cargo.toml -o target/about.html
ISCC.exe "/DAppVersion=$version" installer\raswitcher.iss
```

This writes `target\installer\RASwitcher-<version>-setup.exe`. It installs for the current user into `%LocalAppData%\Programs\RASwitcher`, adds the Start menu entry with the app ID, registers the `raswitcher:` link type, and places `about.html`, `LICENSE`, `NOTICE.md`, and both font license texts next to `raswitcher.exe`.

## Contribute

Problems, ideas and pull requests are welcome. [`CONTRIBUTING.md`](CONTRIBUTING.md) has the rules.

## Credits

RASwitcher is a Rust port of the switching logic in [TcNo Account Switcher](https://github.com/TCNOco/TcNo-Acc-Switcher) by TroubleChute (Wesley Pyburn). It is a separate project, and TroubleChute has nothing to do with it. [`NOTICE.md`](NOTICE.md) names every other source.

RASwitcher is free software under the [GNU General Public License, version 3](LICENSE). It has no connection to Valve, Microsoft, Epic Games or any other company whose launcher it opens.
