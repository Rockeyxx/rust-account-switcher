# Porting TcNo's code

The app is a Rust port of [TcNo Account Switcher](https://github.com/TCNOco/TcNo-Acc-Switcher) v4.0.10, which is written in Go. The tools in this folder record what a Go function returns, and a Rust test compares the Rust function with that recording. Nothing here is part of the app.

## What you need

- A Linux PC with Go 1.27, Wine 11, bubblewrap, Python 3, rustup and [rust-anything](https://github.com/erkamyaman/rust-anything) 6.3.0 (`cargo install rust-anything --version 6.3.0`).
- TcNo's code in the main checkout. All worktrees use the same copy:

```bash
git clone --branch v4.0.10 --depth 1 https://github.com/TCNOco/TcNo-Acc-Switcher reference/tcno
(cd reference/tcno && go mod download)
```

`cut.sh` loads a few more files of Go libraries when it runs for the first time.

## The sandbox

`sandbox.sh` runs a command without the home folder and without the internet. TcNo's code deletes and replaces login files, and Wine changes the file types of the desktop, so both run only in there.

`cargo test --target x86_64-pc-windows-gnu` uses the sandbox by itself, because `.cargo/config.toml` names it as the runner. If a tool of the sandbox is missing, the test program does not start.

Everything the sandbox writes goes to a work folder outside the repository. `work-folder.sh` prints it. Each branch has its own, so several worktrees can record at the same time. The first run in a new work folder takes about 30 seconds longer, because it sets up Wine.

## The cut copy of TcNo

`cut.sh` makes `work/`, a copy of TcNo with only what the port needs. `record.py` calls it when a file in this folder has changed, so you rarely start it yourself. The copy contains:

- The 527 functions of `keep.txt`, and TcNo's Linux versions of them.
- Stand-ins for the 90 functions of `stubs.txt`, which RASwitcher replaces, such as TcNo's log. They are in `stubs/<Go package>/`, and TcNo's own `Platforms.json` is built into one of them.
- Doors. rust-anything calls only public functions, so each private function gets a public one that calls it. The door of `windowsReservedFileStem` is `PortWindowsReservedFileStem`.
- TcNo's tests that need no removed function. `tests.txt` names 13 that cannot pass because of a stand-in, with the reason.

`test-cut.sh` runs these tests on both systems. Two failures are known: `TestReadBytes_truncatedReturnsError` on both, and `TestApplyConfigOverridesLeavesConfiguredFileUntouched` in Wine, because of the way the test folder is connected.

## Port one Rust file

`keep.txt` names the Go functions for each Rust file. The example is `paths.rs`, which has functions from two Go packages. Files in a folder are written with it, such as `steam/vdf.rs`, and their unit is called `steam_vdf`.

1. Record. One command does all Go packages of the file on both systems, in about 10 seconds. Files whose functions wait for programs, such as `os/windows/process.rs`, take up to 2 minutes. The result is `paths.linux.jsonl` and `paths.windows.jsonl` in `crates/core/tests/cases/`.

   ```bash
   port/record.py paths.rs
   ```

2. Read the lines with `NOT RECORDED`. Each function there needs a door written by hand, see below. A function that exists only on Windows is listed for Linux and needs nothing.
3. Write realistic inputs into `inputs/paths.jsonl`, one call per line, and record again. The generated inputs are too weak alone. In a trial, a wrong port passed 422 of them. Use made-up names and `example.com`.
4. Write the Rust functions. Then add `crates/core/tests/port_cases/paths.rs`, which says which Rust function stands for which Go function, and add the unit to `units!` in `crates/core/tests/port_cases.rs`.
5. Compare on both systems. All cases have to match. A call without a Rust function fails the test too.

   ```bash
   cargo test --package raswitcher-core --test port_cases
   cargo test --package raswitcher-core --test port_cases --target x86_64-pc-windows-gnu
   ```

6. Break the Rust function in a few places and see that cases fail. If none does, add inputs.

`--count 2000` generates ten times as many inputs. Use it to look for differences, and do not commit that recording.

## Doors written by hand

They go into `doors/<Go package>/doors_<unit>.go`, for example `doors/internal/platform/doors_paths.go`. Every function there whose name begins with `Port` is recorded for this unit. If it has the name of a generated door, it takes its place. What several units need goes into `doors/<Go package>/doors.go`, which is not recorded.

rust-anything needs plain types: text, numbers, booleans, lists, maps, and structs with public fields that are declared in the same file. A door has to translate everything else.

| The Go function | What the door does |
| --- | --- |
| Returns nothing | Returns what the function has changed |
| Is a method | Makes the value that the method belongs to, and calls it |
| Takes or returns a pointer, a function, an interface or a private type | Takes and returns plain values. `PortExpandRegex` returns what the expression finds |
| Needs files | Takes their contents as a map, writes them into a new `os.MkdirTemp` folder, calls the function and returns the contents afterwards. The path of that folder has a random name, so cut it out of results and error texts |
| Works with files or folders anywhere | Calls `portfiles.In`, which does the above and also returns the folders. In Rust, `TestFolder` from `tests/port_cases/folder.rs` does the same. `portfiles.Cause` names what an error means, as `Error::cause()` does |
| Remembers its first result, or needs TcNo's folders | Resets it first, as `PortAccountCacheDir` does with `ResetForTest` |
| Needs another answer from a stand-in | Sets it first: `basic.PortLoginFolder`, `platform.PortFolder`, `platform.PortSettings`, `security.PortEncrypted`, `steam.PortSteamFolder`, `accountstore.PortRecords` |
| Reads variables such as `AppData`, or the home folder | Takes them as its first argument, see below |

Write `//port:only-inputs` above a door if generated inputs make no sense for it, for example because they would be file names that Windows refuses.

## The same folders and variables on both sides

Rust functions take folders and variables from `os::Folders`, and never from the environment. Go functions read the environment. A recorded call therefore carries its variables as the first argument:

- In Go, the door gets `variables map[string]string` and calls `platform.PortEnvironment(variables)`. It sets exactly these and empties all others that TcNo reads. A new variable has to be added to its list.
- In Rust, `Environment::read(&args[0])` from `tests/port_cases/environment.rs` makes a `Folders` with the same values. It names no folders, except for `HOME` on Linux. A function that falls back to the variables, as `folder_placeholders` does for Documents, can still be compared.
- A function that needs the whole `System` gets `os::fake::Fake`. Set each variable of the call with `set_variable`, because `Fake` knows a value for the common ones.

## The same files on both sides

A function that reads files gets them as a list in the call, such as `["Logs/new.log=text", "Logs/old.log=text", "empty/"]`. The first file is the newest, and each one after it is an hour older. The content `@discord/leveldb` copies a file or folder from `crates/core/tests/files/`. In the other arguments and in the results, `{root}` stands for the test folder. In Go, `platform.NewPortFiles` makes the folder, and in Rust `Files::new` from `tests/port_cases/files.rs`.

A copied file can be damaged on the way: `@battle.net/large.db|cut:900` keeps its first 900 bytes, and `@battle.net/large.db|set:16:0d05` writes these two bytes at byte 16.

`port/inputs/databases.py` made the databases in `crates/core/tests/files/` with the real SQLite and LevelDB. It explains what it needs. `port/inputs/caches.py` made the cache and log files of EA, GeForce NOW, Rockstar, Ubisoft and Battle.net there. All accounts in there are made up.

If `port/inputs/<unit>.py` exists, it prints `<unit>.jsonl`. Change the script and run it, not the file.

## Rules for the comparison

- Do not loosen it to make a case pass. There is one exception: the text of an error that comes from Windows itself, because Wine uses other words. Let the door return the number of the error, compare it with `Error::cause()` or the number there, and name the function here.
- TcNo's own error texts are compared as text. The Rust error carries them in `Unexpected` and in `tried` of `System`. Texts that come from a library of Go, such as its JSON reader, become a fixed word in the door, for example `invalid`.
- All calls run in one program. A door must not depend on the calls before it. The Rust test runs several calls at the same time, so they must not share anything there either.
- Recordings must be the same each time. Leave times, random names and test folders out of the results.

## Intended differences

A direct port comes first and must show no difference. Then the changes from the table "Intended differences to Go" in [the design](../docs/designs/raswitcher.md) are made. New tests replace the recorded cases that no longer fit, and this table names them.

| Rust file | What is different | Cases that were replaced |
| --- | --- | --- |
| `paths.rs` | `%Documents%` is the folder that the system names | None. The recorded calls name no such folder, and then the one in the user's folder counts, as in TcNo. The new test is `documents_are_where_the_system_says` |
| `paths.rs` | `clean` has no copy of a mistake in Go's `filepath.Clean`. On Windows, Go turns `./b:x/../..` into `.\.`, and Rust into `.`, which is the same folder | None are recorded. 3 of 28,494 random cases showed it |
| `paths.rs` | `recipe_regex` accepts `a**`, which Go refuses | One input was left out. No recipe has such an expression |
| `recipe/catalog.rs` | A drive such as `C:\` has no program name. Go returns `\` | Two inputs were left out. The new test is `a_folder_has_no_program_name` |
| `recipe/catalog.rs` | The name of a closing method is ASCII. Go also accepts the Kelvin sign as a K | One input was left out |
| `recipe/transforms.rs` | `substring` writes a replacement character where it cuts through a character. Go keeps half of it, which is no text any more | Five inputs were left out. The new test is `half_a_character_becomes_a_replacement_character` |
| `recipe/select.rs` | `replace_yaml` changes only the value, or adds a line. It leaves an unusual file as it is. TcNo writes the whole file again | None. TcNo's function belongs to `recipe/overrides.rs`. The new tests have `yaml` in their names |
| `recipe/select.rs` | The YAML library follows version 1.2. TcNo reads `017` as an octal number, `1_000` as 1000 and `2026-12-22` as a date | Such inputs were left out. No recipe reads a number or a date from a YAML file |
| `recipe/leveldb.rs` | It reads a copy of the database in memory. TcNo opens the real one, and copies it to the disk only if it is locked. The Rust library cannot open a database without changing it, and a copy on the disk would have login tokens in it | None. The new test is `the_real_database_stays_as_it_is` |
| `recipe/leveldb.rs` | It finds values that Discord is just moving from a log into a table, as the original LevelDB does. TcNo's library leaves out 270 of the 900 values in `discord/large` | One input was left out. The new test is `values_that_are_being_tidied_up_are_found` |
| `recipe/sqlite.rs` | The text `1_0` is no number, as in SQLite. In TcNo it is 10 | One input was left out. No recipe has such a value |
| `fsutil.rs` | A copy goes into a temporary file first, keeps the time of the original and then replaces the old file | Two calls that copy a folder as if it were a file. TcNo leaves an empty file behind. The new tests are `a_copy_keeps_the_time_of_the_file` and `a_failed_copy_changes_nothing` |
| `fsutil.rs` | Copying, removing and patterns do not follow links. A link among the files of a login fails the copy | None, because no recorded call has a link. New tests: `links_are_not_copied_and_not_written_through`, `removing_a_link_leaves_its_target` and `a_pattern_does_not_lead_through_a_link` |
| `fsutil.rs` | A locked file is tried again for 5 seconds. TcNo tries 5 times within 150 ms to read or replace a file, for 2 seconds to remove one, and only once to copy one | Four calls with 5 or more failures. Also twelve that write to a path that is a folder, because Windows denies access there and TcNo tries that again too. In Rust, this fails at once, see `a_failed_copy_changes_nothing`. The other new tests are `a_short_lock_is_waited_for_and_a_long_one_is_not` and, on Windows, `a_file_that_another_program_has_open_is_tried_again` |
| `fsutil.rs` | Only `*` and `?` make a pattern. `[` and `]` are normal characters, so a folder such as `D:\[Games]\Steam` works. In Go, `[a-c]` stands for one of these letters. On Linux, `\` still takes the meaning away from the character behind it, as in Go | 17 calls with a `[`: one each of `PortHasGlobPattern` and `PortGlobPatternBaseDir`, and 15 of `PortGlob`. Also two of `PortSelectYAMLValue` in `recipe/select.rs`, 24 of `recipe/registry_dump.rs`, 8 of `recipe/session_paths.rs` and 4 of `recipe/variables.rs`, which use these patterns. The new tests are `square_brackets_are_normal_characters` and, in `safe_delete.rs`, `square_brackets_are_no_pattern` |
| `vault.rs` | A saved login keeps the exact times of its files. Go rounds them to seconds | None. The recorded calls compare the seconds. The new test is `the_times_come_back_exactly` |
| `safe_delete.rs` | It also refuses a path that is not complete, a folder that holds one of the user, the system or the launcher, such as `%AppData%\..`, a path that leads out of the folder of its placeholder, and a pattern that comes from an ID. Links, short names and other ways to write a path do not get around this | 20 calls of `ResolveSafeDeletePattern`, and the calls of `ValidateDeleteTargetPath` except for 8. The new tests are in `safe_delete.rs` |
| `safe_delete.rs` | A pattern that is not valid is an error. Go finds nothing and goes on. This can only happen on Linux, with a `\` at the end | One call with `[*`, which is valid now. The new test is `a_pattern_finds_what_is_there` |
| `safe_delete.rs` | Dots at the end of a name do not count, as on Windows | One call of `samePath` |
| `registry.rs` | A list of texts and a value of a rare type come back as they were. In Go, a list gets one more empty text with each save, and a rare type becomes binary data | Twelve calls of `PortRegistryRoundTrip`. The new test is `a_saved_value_comes_back_as_it_was` |
| `steam/vdf.rs` | A text that is not UTF-8 can be read, and its bytes stay when something else in the file changes. A mark for UTF-8 at the start of the file is skipped here. In Go, `ParseLoginUsers` does that | One input was left out. The new test is `bytes_that_are_no_text_stay` |
| `steam/vdf.rs` | The binary form of these files is not read, because the app needs only text files. A zero inside of a file means that it is damaged | None are recorded. The new test is `a_file_of_zeros_is_damaged` |
| `steam/root.rs` | It also looks in the folder that Steam names in the registry, and it counts only folders with Steam's program. TcNo returns the first folder even if nothing is there | 46 calls of `accountsRoot`, 13 of `SteamExePath`, 3 of `defaultFolderPath` and one of `steamExeBaseName`. The calls with the Linux folder are among them, because it comes last here. The new tests are in `steam/root.rs` |
| `steam/login_users.rs` | Only the marks that select an account change. The "remember me" mark of the other accounts stays, missing marks are added only for the selected account, and rows without a name are kept. TcNo writes the whole list anew | The direct port matched all 2619 calls. `steam_login_users.py` now gives `writeLoginUsersAndAutoLogin` only lists that have all marks, where both do the same. The new test is `only_the_marks_change` |
| `steam/login_users.rs` | A damaged list never replaces its backup, and an empty one does not either. A list without accounts counts, or the last removed account would come back from the backup. A missing list is an empty one. A list that another program has locked is an error, and the backup is not used | The calls with such lists were left out. New tests: `a_damaged_list_never_replaces_its_backup`, `the_last_removed_account_stays_away` and `a_list_that_cannot_be_opened_is_not_a_damaged_one` |
| `steam/login_users.rs` | The outer section has to be `users`. TcNo also takes it from inside of another section, and any section whose first entry looks like a Steam ID. No Steam writes such a file | The calls with such lists were left out |
| `steam/login_users.rs` | An account without a name for the sign-in cannot be selected, also if Steam still lists it | One call of `preflightSwitchTarget`. The new test is `an_account_without_a_name_for_the_sign_in_cannot_be_selected` |
| `steam/login_users.rs` | A `config.vdf` that is missing or damaged stays as it is, and that is no error. The app always turns the chooser off, so the calls that turn it on were left out | One call of `setShowSteamSwitcher`. The new test is `the_chooser_is_turned_off_where_it_is_on` |
| `steam/process.rs` | Steam's Windows service is left alone. If Steam does not run, nothing is started to close it. While Steam updates itself, the app waits before it closes Steam | None are recorded, because these functions start and end programs. New tests in `tests/steam.rs`: `a_closed_steam_is_not_closed_again` and `an_update_of_steam_is_not_interrupted` |
| `steam/process.rs` | A Steam that does not appear after the start is started again after 5 seconds, and the watch begins when it has appeared. TcNo starts it again after two looks | None. The recorded calls compare the watch alone. The new test is `a_slow_steam_that_vanishes_after_it_appeared_is_started_again` |
| `import/index.rs`, `import/riot.rs` | Nothing is written into TcNo's folder. The files of an older Riot login go to another folder | None. The door returns TcNo's folder afterwards, and the Rust test compares the other folder with it. It also checks that the first one is unchanged. New tests: `crates/core/tests/import.rs` |
| `import/riot.rs` | `\` separates folders in the path of a recipe on Linux too. In Go, no older Riot login is found there | None. The recorded calls have a path with `/` |
| `recipe/registry_dump.rs` | An empty registry value comes back empty and with its type. TcNo deletes it. The saved copy marks it with `"empty": true`. Without the mark, an empty text means that there was no value, as in the files of TcNo | None. Restoring an empty text still deletes the value. The new test is `every_value_comes_back_with_its_type_also_an_empty_one` |
| `recipe/registry_dump.rs` | A value that did not exist is deleted, also if its type is not known, and so are values of the other account that fit a pattern. TcNo leaves them | Four calls with neither a text nor a type. The new tests are `a_value_that_did_not_exist_is_deleted`, `a_pattern_comes_back_without_values_of_the_other_account` and `an_empty_text_from_tcno_means_that_there_was_no_value` |
| `recipe/registry_dump.rs` | A text keeps the spaces at its ends, and a text that begins with `(hex)` stays a text. A name may end with a type, such as `Login:DWORD`, which TcNo takes for the type | Three calls with a text of one space. The tests are the ones above |
| `recipe/session_paths.rs` | A path has to pass the stricter `safe_delete.rs` too, which refuses some paths with another text | Eight calls with `relative/x` and `YAML_SELECT::a::b`. The new test is `folders_of_the_user_and_the_system_are_never_moved` |
| `recipe/session_paths.rs` | The folder beside a moved one is called `.raswitcher-session-reset-<number>`, with the first free number. TcNo's has its own name and a random number | None, because the calls name it `{0}`. The new test is `a_holder_that_is_left_from_before_is_not_used_again` |
| `recipe/launcher_data.rs` | The address of a picture has to begin with https, and its server has to be a plain name with a `/` behind it. For Rockstar, it has to be exactly `prod-avatars.akamaized.net`. TcNo also accepts http, and looks for Rockstar's name anywhere in the address | 88 calls of `PortRockstarAvatarURL` and `PortParseRockstarAvatarURL` with 11 addresses, and 110 of the EA functions with five kinds of answers. The new tests are `only_https_addresses_with_a_plain_server_name_have_a_server`, `a_rockstar_picture_comes_only_from_the_known_server` and `an_ea_picture_without_a_safe_address_is_skipped` |
| `recipe/variables.rs` | If a saved account has no copy of a LevelDB, nothing is read. TcNo reads the launcher's own database then, which can belong to another account | None are recorded. The new test is `a_value_of_the_open_account_is_never_taken_for_a_saved_one` |
| `recipe/variables.rs` | If several entries of `LoginFiles` contain a file, the most exact one says where the copy is. TcNo takes any of them, so its answer changes from run to run | Inputs in which this matters were changed. The new test is `the_most_exact_entry_says_where_the_copy_is` |
| `recipe/variables.rs` | The copy of a file is also found if the recipe writes the path in other capital letters | Four calls, and one of `recipe/save.rs`. The new test is `capital_letters_do_not_matter_for_a_saved_place` |
| `recipe/save.rs`, `recipe/clear.rs`, `recipe/restore.rs` | A file or registry value that exists but cannot be copied, deleted or written fails the step. TcNo often only logs this and goes on. A file that the recipe saves under an empty name is copied too | Two inputs were left out: a folder in the place of the app's own ID file, and a pattern without a saved copy although the recipe requires all files. The new test is `a_change_that_fails_leaves_one_whole_login` in `crates/core/tests/recipes.rs` |
| `recipe/clear.rs`, `recipe/restore.rs` | What names the account is deleted first and written last, also in the registry. Discord's database is copied next to its place and renamed at the end. The order is not visible in the recorded cases | None. The new test is `an_app_that_is_ended_never_leaves_half_a_login_with_a_name` |
| `recipe/clear.rs` | The paths go through the stricter `safe_delete.rs`, which refuses some with another text | None. The recorded calls stay in the folders that both allow |
| `recipe/clear.rs` | The files that only Add account deletes are moved aside, and come back if the user cancels. If one of them did not exist before, Cancel deletes the one that the sign-in has created. What an earlier job could not delete is thrown away before the next change. The recipe of OBS Studio clears nothing, so Add account deletes only the app's own ID file there | None. `PortClearLoginForAddNew` compares which files are chosen. The new tests are `a_new_account_starts_with_nothing_of_the_earlier_one`, `what_a_cancelled_sign_in_has_created_is_gone` and `what_an_earlier_job_has_left_aside_does_not_come_back` |
| `recipe/restore.rs` | A saved value is written into the JSON file as it is. Go writes `<`, `>` and `&` as escapes, which mean the same | None. No recorded call has these characters |
| `recipe/save.rs` | A file that the recipe names in full and that the older copy of the login has must still be there. Otherwise the launcher has signed out, and the older copy stays. A folder that cannot be read is an error, so it does not look as if nobody was signed in | None. The new tests are `a_launcher_that_has_signed_out_does_not_replace_a_saved_login` and `a_folder_that_cannot_be_read_stops_the_switch` |
| `recipe/epic.rs` | There are no recovery copies, no files in a separate folder before the change, and no marks for the next three switches. If a step fails, the login from before is written again. The files keep their times. A saved login that is a list instead of an object is refused | None. The new tests are in `crates/core/tests/recipes.rs` |
| `recipe/overrides.rs` | Only the value changes. A file that is not written as expected stays as it is, and the file keeps its time | One input, `other.new` in an unusual file, was left out |
| `recipe/install.rs` | The two versions of the Epic Games Launcher are told apart by the folder of the program. Spotify and WhatsApp count only if Windows has their package | None. The recorded calls compare which program a shortcut leads to |
| `recipe/riot.rs` | Only `https` is accepted. TcNo also accepts `http`, which the Riot Client does not use | None. No input has `http` |
| `recipe/pictures.rs` | For `<folder>\%LARGEST%.jpg`, the largest picture of this folder is taken. TcNo looks in the folder above, so it never finds one of GOG Galaxy | Inputs with such a path and a picture in the folder were left out, because TcNo finds nothing there. The new test is `the_largest_file_of_the_folder_itself_is_the_picture` |
| `recipe/pictures.rs` | An address counts only if it is on one of the servers in `SECURITY.md`. TcNo takes any. The recorded calls compare `any_picture`, which does not look at the server | None. The new test is `only_known_servers_are_asked` |

Functions of `keep.txt` that cannot be compared:

| Function | What happens with it |
| --- | --- |
| `DataRoot` | It is not ported. TcNo remembers its folder there. In Rust, every function of `import/` gets the folder |
| `ReadFile` | `parse` in `import/index.rs` returns the accounts. The part that writes the new list and a backup into TcNo's folder is not ported. The kind of the texts in `tags` and `accountTags` is not checked, because the import does not use them |
| `copyOpErr` | It is not ported. It puts the name of the launcher into the text of an error. In Rust, the text in `System` already says what was tried |
| `ForgetAccount` | It is written anew in `jobs.rs`, because `accounts.json` replaces TcNo's file `ids.json`. The signed-in account cannot be removed. `tests/switch.rs` checks it |
| `launchAfterCompletedSwitch`, `launchAfterCompletedOperation`, `runSaveWithRelaunch`, `reportFlowWarning` | They are written anew as steps in `switch.rs`. As in TcNo's tests, a failed start does not undo a switch, and the launcher opens again after a failed save only if it was open. `tests/switch.rs` checks both |
| `syncDirBestEffort` | It is a part of `write` in `fsutil.rs`, and it returns nothing |
| `coerceToString` | It turns a value of any Go type into text. In Rust the value is text already |
| `isVolumeRoot` | This is compared, but not with `//`. TcNo asks it only about clean paths, and Windows writes that one as `\\` |
| `leveldbLockedDirROSnapshot`, `copyFileWideShare` | The copy in memory takes their place |
| `Compare`, `Name`, `Separator`, `Successor` of `indexedDBComparer` | They are not ported, because the Rust library does not look at the name of the order. The database `discord/indexeddb` has such a name and is compared |
| `previewLevelDBValue` | It is not ported. It shortens a value for TcNo's log, and RASwitcher never logs values |
| `yamlToJSONCompatible` | It is a part of `yaml_to_json` in `recipe/select.rs`, and `PortReadYAMLAsJSON` covers it |
| `mapSavedLevelDBReference`, `resolveBuiltInUserID` | `PortResolveDescriptorVariables` and `PortResolveBuiltInRuntimeVariables` cover them |
| `firstCacheValue`, `cacheDataFiles`, `sortByModDesc`, `readCacheFile` | They take or return private types, or return nothing. The calls that read whole folders cover them, such as `PortEAImageSource` |
| `firstLargeURL`, `parseEANameFromPlayerWindow`, `parseEAStringField`, `isURLBoundary` | They are parts of the functions for EA and Rockstar, and the calls of those cover them |
| `KeyValueToText`, `writeKV`, `LoginUsersToKeyValue` | `PortLoginUsersToText` compares all three. In Rust, `add_section` adds one row to a file, and the comparison begins with a file without rows. A list without rows is not compared, because TcNo writes an empty file then |
| `unescapeTree` | It is a part of `parse` in `steam/vdf.rs`, and `PortReadBytes` covers it |
| `defaultFolderPathFor` | It is compared through `defaultFolderPath` |
| `defaultSteamExeNameFor` | TcNo needs it only if `Platforms.json` cannot be read. The name for Linux is in `program_name` |
| The functions of `session_paths.go` that take a private type | `PortSessionPaths` calls them in many orders and compares what is on the disk after each step |
| `loginUserFromRecord` | It is compared through `knownAccountAsLoginUser` and `writeLoginUsersAndAutoLogin`. TcNo also keeps the time of the last logon and the offline marks of an account that Steam has lost, and RASwitcher does not |
| `CloseSteam`, `nativeQuitOpts`, `steamNativeQuit` | They are written anew as `close` in `steam/process.rs`. `PortDescriptorQuitArgs` compares the option for Steam |
| `watchSteamLaunch`, `beginSteamLaunchWatch`, `stopSteamLaunchWatch`, `startIfCurrent` | `PortRelaunchIfSteamVanishes` compares when Steam is started again. In TcNo this runs in the background, so a later switch has to stop it. In Rust the job itself watches, and `close` ends the watch |
| `resolveSteamRootQuiet`, `steamIsRunning` | `find` in `steam/root.rs` and `is_open` in `steam/process.rs` take their place |
| `SwapToAccount`, `LaunchSteamOnly` | They are written anew as the steps in `switch.rs`, with the functions of `Steam` in `steam/mod.rs`. `tests/steam.rs` checks them |
| `buildSteamArgs` | It is not ported, because RASwitcher has no setting for start options |
| `ForgetSteamAccount` | It is written anew as `forget` in `steam/mod.rs`. It also deletes the saved login. `PortRemoveSteamAccountFromVDF` compares the change of the list |
| `writeAutoLogin` | `PortWriteLoginUsersAndAutoLogin` compares it |
| `isSharingViolationErr` | `Cause::of` takes its place, and it looks at the number. On Linux it also knows error 26, a running program that cannot be written. TcNo does not, and that input was left out |
| `SaveCurrent`, `SwapTo`, `AddNew`, `PrepareFlow`, `readDescriptor`, `resolveExeFolder`, `LaunchBasic` | They are written anew as the steps in `switch.rs` and the functions of `recipe/mod.rs`. `crates/core/tests/recipes.rs` checks them for all 27 launchers |
| `ClosePlatform`, `killPlatformExes`, `descriptorNativeQuit`, `primaryExeImageForKill`, `electronBeforeKillSynth`, `launchBasicNoStatus`, `launchBasicNoStatusAs`, `CheckAdminForPlatform` | They are written anew in `recipe/run.rs`, because they start and end programs. The tests are in the same file |
| `saveLoginEntry`, `saveRegistryLoginEntry`, `saveJSONSelectLoginEntry`, `saveFileLoginEntry`, `saveUniqueIDRegistry`, `regDumpValues`, `writeRegistryDump` | `PortSaveCurrentAfterKill` and `PortSaveRegistry` cover them |
| `restoreLoginEntry`, `restoreJSONSelectLoginEntry`, `restoreFileLoginEntry`, `restoreUniqueIDRegistry`, `resolveRegistryDirSwitchFile` | `PortLogin`, `PortLoginRegistry` and `PortResolveSwitchFilesToClear` cover them |
| `shouldRestoreSavedSession`, `resetLoginPreservingKnownSession` | They are not ported. RASwitcher always restores a login that it has saved, and the way back in `switch.rs` keeps the earlier one |
| `validateRequiredLoginFiles`, `validateSavedLoginSession` | `PortValidateLiveLoginFiles` and `PortValidateSavedLoginFiles` cover them |
| `uniqueIDForAccountName` | It is not ported, because an account is named by its ID and never by its name |
| The functions of `epic_new_launcher.go` that take a private type | `PortCredentialSession`, `PortSaveSession`, `PortRestoreSession` and `PortClearSession` cover them. The ones that overwrite memory with zeros are not ported |
| `isRiotClientAPI`, `RiotClientAPIValue` | `PortIsRiotClientAPI` and `PortRiotClientValue` cover them. The second one asks a small server that the door starts |
| `FindExeViaShortcuts`, `ResolveLnkTarget` | `PortProgramOfShortcut` covers them |
| `mapLiveBuiltInToSavedPattern` | It is `saved_place` in `recipe/variables.rs`, which also takes a path with a pattern. `PortValidateSavedLoginFiles` covers it |
| `clearSwitchFiles`, `configOverrideOwned`, `resolveRiotClientAPIValue` | `PortResolveSwitchFilesToClear`, `PortApplyConfigOverrides` and `PortRiotClientValue` cover them |
| `uniqueFromLevelDB`, `uniqueFromYAMLSelect`, `uniqueFromBuiltIn`, `uniqueFromCreateIDFile`, `uniqueFromFileRegex`, `uniqueFromJSONSelect`, `uniqueFromProtectedJSONSelect`, `builtInUniqueIDRockstarEmail`, `registryCellToUniqueString` | `PortReadUniqueID`, `PortReadProtectedUniqueID` and `PortUniqueFromRegKey` cover them |
| `descriptorJSONResult`, `descriptorJSONString`, `readDescriptorJSONFile` | `PortSelectDescriptorJSON` and `PortReadProtectedUniqueID` cover them |
| `ResolvePlatformLaunch`, `ConfirmPlatformExePath`, `GetPlatformInstallFolder`, `getPlatformInstallFolderUnlocked`, `ResolvePlatformExeFullPath`, `resolvePlatformExeFullPathUnlocked`, `platformDetected` | They are written anew as `find` in `recipe/install.rs`, because TcNo reads its settings in them |
| `OrderedLnkPathsForTitle`, `DesktopSearchDirs`, `findExeViaStartMenuShortcuts` | `PortShortcuts` and `PortProgramOfShortcut` cover them |
| `disabledByDefaultPlatforms`, `seedDisabledPlatformsForFirstLaunch`, `adoptNewPlatforms`, `platformOnByDefault`, `sliceToSet`, `setToSortedSlice` | `PortShownLaunchers` covers them. They are `show_new` in `recipe/install.rs` |
| `platformProfileImageSourceFromSavedAccount`, `platformProfileImagesSavedPerAccount` | They are not ported. RASwitcher reads the picture only while it saves the login, and then the launcher's own files are those of this account |
| `platformProfileImageSource`, `descriptorBuiltInProfileSource`, `builtInPatternFallbacks`, `builtInPatternPath`, `descriptorCachedJSONSaveName`, `suggestedSaveAccountName` | `PortSaveProfileImage` and `PortPlatformSuggestedSaveName` cover them |

## Take over a later version of TcNo

This has not been tried yet.

1. Clone the new version next to the old one, and compare the Go files that `keep.txt` names. Compare `Platforms.json` too.
2. Correct `keep.txt` and `stubs.txt` where functions were added, moved or removed. `cut.sh` stops and names each function that a kept one needs and that is in neither list.
3. Put the new version in the place of `reference/tcno`, and record all units that have changed functions.
4. Port the changes until all cases match. The recorded cases of all other units stay as they are.

## Decisions

- `unicode-properties` stays at exactly version 0.1.4. It has the Unicode 17 tables of Go 1.27. The import has to find TcNo's folders by the same names, and with other tables some letters would become underscores. All 1,112,064 characters were compared.
