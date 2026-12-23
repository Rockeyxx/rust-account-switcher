# Contributing

Thank you for helping. RASwitcher handles saved logins, so its rules are strict where a mistake could cost somebody an account.

## Report a problem

Open an [issue](https://github.com/Rockeyxx/rust-account-switcher/issues) with the launcher, the version of RASwitcher and Windows, what you did, and what happened. The file `Logs\raswitcher.log` in `%LocalAppData%\RASwitcher` helps, because it holds no names and no logins. Read it before you attach it.

- Never post a saved login, a token, a mail address, an account ID or a file from the `Vault` folder. Cover names in pictures.
- For a security hole, use the private way in [`SECURITY.md`](SECURITY.md).

## Before you write code

- Small corrections can come right away as a pull request.
- For a new feature, a new launcher, or a change of the look or the texts, open an issue first. The owner decides about the product, and [the design](docs/designs/raswitcher.md) says what is planned and what was rejected.
- [`AGENTS.md`](AGENTS.md) says how far each part is, and has the commands for builds and tests. It is meant for people as well as for AI tools.

## Rules for a pull request

1. Nobody pushes to `main`, not even the owner. Fork the repository or make a branch, and open a pull request. GitHub refuses everything else.
2. One change per pull request, as small as possible. It is merged as one commit, so its title is a short conventional message, such as `fix(core): keep empty registry values`.
3. New behavior comes with a test that fails without it. A test never touches real accounts, launchers or folders of the PC. `crates/core/src/os/fake.rs` is the stand-in for Windows.
4. GitHub's checks have to be green. A change of documents alone starts none. Run format, lints and tests on your PC first. The commands are in [`AGENTS.md`](AGENTS.md#commands).
5. Code that reads, saves, moves or deletes a login needs a careful review. Say in the text what happens if the app is ended at any moment in between. The earlier login has to survive that.
6. A change for a launcher says whether you tried it with the real launcher and two accounts of your own, and with which version of Windows.
7. Ported functions behave like the ones of TcNo Account Switcher. [`port/README.md`](port/README.md) says how to compare both, and lists the intended differences.
8. No account names, mail addresses, IDs, tokens or home folder paths in code, tests, recordings, pictures or messages. The history is public and cannot be taken back.
9. Say what you have not tested. If an AI tool wrote a part, read and understand it before you send it. You answer for it.

The owner reads every pull request and can say no, also to good code that does not fit the plan.

## License

RASwitcher is under the [GNU General Public License, version 3](LICENSE). By sending a change you agree that it is published under the same license, and you confirm that you may give it. Name the source of code or pictures from somebody else in [`NOTICE.md`](NOTICE.md).
