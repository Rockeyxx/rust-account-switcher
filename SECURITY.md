# Security

## Report a security hole

Please do not open a public issue. Use [Report a vulnerability](https://github.com/Rockeyxx/rust-account-switcher/security/advisories/new) on GitHub, which only the owner can read. Never send a saved login, a token or a file from the `Vault` folder.

## What the app does with your data

There is no release yet. This is what version 1 does according to [its design](docs/designs/raswitcher.md).

### Reads

- The login files, registry values and Windows credentials of a launcher, as named in its recipe in `crates/core/data/Platforms.json`.
- Steam's account list `loginusers.vdf`, its logs, and `local.vdf`. The app compares the saved logins in `local.vdf` and never opens them.
- Steam's `libraryfolders.vdf` and `appmanifest_*.acf`, for the list of installed games in the menu of an account.
- The pictures of accounts that Steam, GOG Galaxy and Origin keep on the PC.
- The Microsoft accounts that Windows knows, with mail address and ID.
- The names and folders of running programs, which program started which one, and whether one runs as administrator. It never reads the memory of another program.
- The accounts that TcNo Account Switcher has saved, when you open the page Import from TcNo. The app changes nothing there.

### Writes

- Its own files in `%LocalAppData%\RASwitcher`. The saved logins there are encrypted with a key that Windows protects for your Windows account.
- The same launcher files, registry values and credentials that it reads, when you switch an account.
- The status that Steam friends see, in the `localconfig.vdf` of a Steam account, if you choose Online, Away or Invisible in its menu.
- A small ID file next to the login of the 11 launchers that do not show who is signed in. It holds a random number.
- One line in Ubisoft Connect's settings, so that Ubisoft Connect ends when its window is closed.
- A daily task in Windows, while a Steam account is saved and the warning or the automatic renewal is on. It starts the app for the check of the logins.
- An entry that starts the app with Windows, if you turn that on.

### Deletes

- The login of the current account in a launcher, after it was saved, when you switch or add an account.
- `multiexe\RainbowSix.exe` in the folder of Rainbow Six Siege, which the game leaves behind for the last account.
- Its own copies, when you remove an account.

### Keys

To close Discord and Spotify, the app brings their window to the front and sends Alt+F4 to it. Before and after that it releases Alt and F4. It sends no other keys and never sends them to another window.

### Servers

The app goes online only while its window is open.

| Server | What for |
| --- | --- |
| `api.github.com`, `github.com`, `*.githubusercontent.com` | The newest version and its download |
| `raw.communitydragon.org` | Pictures of Riot Games accounts |
| `avatars.ubisoft.com` | Pictures of Ubisoft Connect accounts |
| `cdn.discordapp.com` | Pictures of Discord accounts |
| `prod-avatars.akamaized.net` | Pictures of Rockstar accounts |

It also asks the Riot Client on the same PC, at `127.0.0.1`, for the number of the profile picture.

No server gets names, IDs or logins from the app, except that the address of a picture can contain the ID of the account it belongs to.

## What it cannot protect

Another program that runs under your Windows account can open the saved logins, just as it can read the launchers' own files.
