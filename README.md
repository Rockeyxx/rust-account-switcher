# RASwitcher

RASwitcher switches between saved accounts in game launchers such as Steam, Epic Games and Riot, without typing a password each time. It is a native Windows app without a browser inside, so it needs little RAM.

<p align="center"><img src="docs/images/accounts.png" width="640" alt="The window of RASwitcher with 7 made-up Steam accounts, when each was used last, and how many days its login lasts"></p>

The app is being built and there is no release yet. [The design](docs/designs/raswitcher.md) describes version 1, and [`AGENTS.md`](AGENTS.md) says how far the work is.

## What version 1 will do

- Switch accounts in Steam and 27 other launchers, the same ones as [TcNo Account Switcher](https://github.com/TCNOco/TcNo-Acc-Switcher) v4.0.10.
- Switch the profile in the Xbox app. The Microsoft Store account stays as it is.
- Switch the account in the Microsoft Store, which holds the bought games and Game Pass. The Xbox profile stays as it is.
- Start a Steam account as invisible, in offline mode or with a game, from the menu that a right-click opens.
- Show how many days each saved Steam login has left, and renew it before it ends.
- Import the accounts saved in TcNo Account Switcher.

<p align="center"><img src="docs/images/switch.png" width="380" alt="A switch to another account, with a bar for the progress and the seconds since it began"> <img src="docs/images/settings.png" width="380" alt="The settings, with a slider for how many days before the end of a login a warning comes"></p>

It runs on Windows 10 version 22H2 and Windows 11. A Linux version comes after it.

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
- The Xbox app and the Microsoft Store are two separate launchers with their own accounts. But if the Xbox app is open during a switch in the Store, it closes and opens again. Windows can sign it out otherwise.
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
