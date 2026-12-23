# Signed test files

`tests/update.rs` checks the update with these files. `installer` stands for `RASwitcher-1.2.3-setup.exe`. It is a line of text and no program.

| File | Signed by | Text that the signature covers |
| --- | --- | --- |
| `main.minisig` | `main.pub` (Ed25519) | `version:1.2.3 file:RASwitcher-1.2.3-setup.exe` |
| `spare.minisig` | `spare.pub` (SLH-DSA) | the same |
| `older.minisig` | `main.pub` | `version:1.2.2 file:RASwitcher-1.2.2-setup.exe` |
| `other-version.minisig` | `main.pub` | version 1.2.4, the file of 1.2.3 |
| `other-file.minisig` | `main.pub` | version 1.2.3, the file of 1.2.4 |
| `more-text.minisig` | `main.pub` | the right text and a space |
| `outdated.minisig` | `main.pub` | the right text, but in the old kind of signature that covers the file itself and not its checksum |
| `stranger.minisig` | a third key | the right text. The number of `main.pub` was written into it |

A small program made the keys and signatures on 2026-12-23 with the library `minisign` 0.11.0, and `outdated.minisig` with `ed25519-dalek`. It kept the secret keys only in memory, so they are gone. The keys have nothing to do with the ones that sign real releases. If a test needs another signature, make new keys and replace all files. With the program `minisign`, such a signature is made like this:

```bash
minisign -G -W -p main.pub -s secret.key
minisign -S -s secret.key -m installer -x main.minisig -t "version:1.2.3 file:RASwitcher-1.2.3-setup.exe"
```
