//! Saves, switches, adds and removes accounts of all 27 launchers, with made-up files for each.
//!
//! After every job, all files with their times, all registry values and all credentials are compared
//! with what they were when the same account was signed in before.

#[path = "recipes/pc.rs"]
mod pc;
#[path = "recipes/samples.rs"]
mod samples;

use std::cell::RefCell;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use image::{Rgb, RgbImage};
use pc::{Pc, change_freely, id_of};
use raswitcher_core::error::{Error, Problem};
use raswitcher_core::fsutil;
use raswitcher_core::jobs::Task;
use raswitcher_core::launcher::{KEYS, SignedIn};
use raswitcher_core::os::fake::Call;
use raswitcher_core::os::{Folder, Folders, Hive, Key, Registry, ServiceState, Services, Value};
use raswitcher_core::picture::{MAX_BYTES, Pictures};
use raswitcher_core::recipe::Installed;
use raswitcher_core::recipe::catalog::CATALOG;
use samples::{SAMPLES, Sample};

/// Does something for every launcher, several at once. Reports all launchers for which it fails.
fn for_each(test: impl Fn(&'static Sample) + Sync) {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let failed = std::sync::Mutex::new(Vec::new());
    let work = || {
        while let Some(sample) = SAMPLES.get(next.fetch_add(1, std::sync::atomic::Ordering::SeqCst))
        {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| test(sample)));
            if result.is_err() {
                failed.lock().unwrap().push(sample.key);
            }
        }
    };
    let threads = std::thread::available_parallelism().map_or(4, usize::from);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(work);
        }
    });
    let failed = failed.into_inner().unwrap();
    assert!(failed.is_empty(), "fails for {failed:?}");
}

#[test]
fn the_table_has_every_launcher_with_a_recipe() {
    let others = ["Steam", "Xbox", "Microsoft Store"];
    let keys = KEYS.into_iter().filter(|key| !others.contains(key));
    let mut keys: Vec<_> = keys.collect();
    let mut tested: Vec<_> = SAMPLES.iter().map(|sample| sample.key).collect();
    keys.sort_unstable();
    tested.sort_unstable();
    assert_eq!(tested, keys);
}

#[test]
fn a_login_comes_back_as_it_was() {
    for_each(|sample| {
        let key = sample.key;
        let mut pc = Pc::with_two_accounts(sample);
        // The launcher gives out new logins while it is used.
        for user in ["grizzly", "coyote", "grizzly", "coyote"] {
            assert_eq!(pc.switch_to(user), format!("switched to {user}"), "{key}");
            pc.close_launcher();
            assert_eq!(pc.differences(user), "", "{key}, {user}");
            pc.sign_in(user);
            pc.remember(user);
        }
    });
}

/// OBS Studio keeps the files of all accounts in one folder. Coyote's login was made before Grizzly's.
#[test]
fn a_switch_deletes_the_scenes_of_the_other_account() {
    let mut pc = Pc::with_two_accounts(sample("OBS Studio"));
    assert_eq!(pc.switch_to("coyote"), "switched to coyote");
    assert_eq!(pc.traces_for_the_launcher("grizzly"), [""; 0]);
}

/// With a new time, it would look as if somebody had used the launcher since the switch.
#[test]
fn a_file_with_other_settings_keeps_its_time() {
    let mut pc = Pc::with_two_accounts(sample("BattleNet"));
    let file = pc.system.folder(Folder::Roaming).unwrap();
    let file = file.join("Battle.net/Battle.net.config");
    let time = || file.metadata().unwrap().modified().unwrap();
    let before = time();
    assert_eq!(pc.switch_to("coyote"), "switched to coyote");
    assert_eq!(time(), before);
}

#[test]
fn a_new_account_starts_with_nothing_of_the_earlier_one() {
    for_each(|sample| {
        let key = sample.key;
        let mut pc = Pc::with_two_accounts(sample);
        pc.sign_in("grizzly");
        pc.remember("grizzly");
        pc.cancels_soon();
        let task = pc.add_task();
        let copies = pc.copy_soon();
        assert_eq!(pc.run(task), "Cancelled", "{key}");

        let (_, waiting) = copies.lock().unwrap().pop().unwrap();
        let waiting = pc.started_from(waiting);
        let (traces, signed_in) = (
            waiting.traces_for_the_launcher("grizzly"),
            waiting.signed_in(),
        );
        // The files of OBS Studio are also the settings and scenes of the user, so they stay.
        if key == "OBS Studio" {
            assert_eq!(signed_in, SignedIn::New);
        } else {
            assert_eq!(traces, [""; 0], "{key}");
            assert_eq!(signed_in, SignedIn::Nobody, "{key}");
        }
        // Everything is back, also what a switch does not save.
        pc.close_launcher();
        assert_eq!(pc.differences_after_cancel("grizzly"), "", "{key}");
    });
}

/// Battle.net's browser would mix these files with the cookies of the other account. Its folder can be
/// missing, because programs that clean up a PC delete it.
#[test]
fn what_a_cancelled_sign_in_has_created_is_gone() {
    for has_folder in [true, false] {
        let mut pc = Pc::with_two_accounts(sample("BattleNet"));
        let caches = pc.system.folder(Folder::Local).unwrap();
        let caches = caches.join("Battle.net/BrowserCaches");
        let network = caches.join("common/Network");
        assert!(network.join("Cookies").exists());
        let new = network.join("Cookies-wal");
        assert!(!new.exists());
        if !has_folder {
            std::fs::remove_dir_all(&caches).unwrap();
            pc.remember("grizzly");
        }
        pc.cancels_soon();
        pc.system.after(Duration::from_secs(1), move |_| {
            std::fs::create_dir_all(&network).unwrap();
            std::fs::write(&new, "of the new sign-in").unwrap();
        });
        let task = pc.add_task();
        assert_eq!(pc.run(task), "Cancelled");
        pc.close_launcher();
        assert_eq!(pc.damage("grizzly"), "", "{has_folder}");
    }
}

/// `finish` could not delete these, because another program had them open.
#[test]
fn what_an_earlier_job_has_left_aside_does_not_come_back() {
    for (key, aside) in [
        (
            "BattleNet",
            "Battle.net/BrowserCaches/common/Network/.raswitcher-Cookies",
        ),
        (
            "Epic Games",
            "com.epicgames.eglv2/.raswitcher-session-reset-0/data/Cookies",
        ),
    ] {
        for job in [SWITCH, ADD] {
            let mut pc = Pc::with_two_accounts(sample(key));
            let aside = pc.system.folder(Folder::Local).unwrap().join(aside);
            std::fs::create_dir_all(aside.parent().unwrap()).unwrap();
            std::fs::write(&aside, "of an earlier account").unwrap();
            let task = job(&mut pc);
            let copies = pc.copy_soon();
            pc.run(task);
            let (_, waiting) = copies.lock().unwrap().pop().unwrap();
            for pc in [&pc, &pc.started_from(waiting)] {
                assert!(!pc.has_file_with("of an earlier account"), "{key}");
            }
        }
    }
}

/// It must not look as if nobody was signed in. The switch would not save the login then.
#[cfg(unix)]
#[test]
fn a_folder_that_cannot_be_read_stops_the_switch() {
    use std::os::unix::fs::PermissionsExt;
    let pc = Pc::with_two_accounts(sample("EA Desktop"));
    let folder = pc.system.folder(Folder::Local).unwrap();
    let folder = folder.join("Electronic Arts/EA Desktop");
    let allow = |mode| std::fs::set_permissions(&folder, PermissionsExt::from_mode(mode)).unwrap();
    allow(0o000);
    // An administrator can read it anyway.
    let is_closed = std::fs::read_dir(&folder).is_err();
    let signed_in = pc.launchers[0].signed_in();
    allow(0o700);
    assert!(!is_closed || signed_in.is_err(), "{signed_in:?}");
}

#[test]
fn nothing_is_left_of_a_removed_account() {
    for_each(|sample| {
        let key = sample.key;
        let mut pc = Pc::with_two_accounts(sample);
        let saved = pc.saved_logins();
        let task = Task::Remove {
            launcher: key.into(),
            account: pc.id("coyote"),
        };
        assert_eq!(pc.run(task), "nothing", "{key}");
        assert_eq!(pc.saved_logins(), saved - 1, "{key}");
        let mut traces = pc.traces_of("coyote");
        // The list of accounts keeps its last version until the next change. The scenes of OBS Studio
        // stay when an account is added, so the other account has them too.
        traces.retain(|trace| !trace.ends_with("accounts.last.json"));
        if key != "OBS Studio" {
            assert_eq!(traces, [""; 0], "{key}");
        }
        assert_eq!(pc.differences("grizzly"), "", "{key}");
    });
}

#[test]
fn a_launcher_that_has_signed_out_does_not_replace_a_saved_login() {
    for_each(|sample| {
        let key = sample.key;
        if sample.signs_out.is_empty() {
            assert_eq!(key, "OBS Studio", "it has no accounts of its own");
            return;
        }
        let mut pc = Pc::with_two_accounts(sample);
        pc.sign_out("grizzly");
        let task = pc.switch_task("coyote");
        // It asks only if there is something that it cannot read.
        let agreed = [Problem::SignedInUnreadable];
        let done = pc.run_with(task, &agreed);
        assert_eq!(done, "switched to coyote", "{key}");
        pc.close_launcher();
        assert_eq!(pc.differences("coyote"), "", "{key}");
        assert_eq!(pc.switch_to("grizzly"), "switched to grizzly", "{key}");
        pc.close_launcher();
        assert_eq!(pc.differences("grizzly"), "", "{key}");
    });
}

/// How a job is made for a test, after the plan for its changes.
type Job = fn(&mut Pc) -> Task;

const SWITCH: Job = |pc| pc.switch_task("coyote");
/// The user cancels it after 3 seconds.
const ADD: Job = |pc| {
    pc.cancels_soon();
    pc.add_task()
};

/// Every change fails once. Then one of the two accounts is signed in with its whole login.
#[test]
fn a_change_that_fails_leaves_one_whole_login() {
    for_each(|sample| {
        let ready = just_signed_in(sample);
        for job in [SWITCH, ADD] {
            let fails = |number: &u32| {
                let mut kinds = [false, true].into_iter();
                kinds.all(|crashes| fails_once(&ready, job, *number, crashes))
            };
            let changes = (1..).take_while(fails).count();
            assert!(changes > 3, "{}: hardly a change", sample.key);
        }
    });
}

/// The user of Grizzly has just signed in again. So the saved login is older, and the launcher's own
/// browser has files, which no saved login has.
fn just_signed_in(sample: &'static Sample) -> Pc {
    let mut pc = Pc::with_two_accounts(sample);
    pc.sign_in("grizzly");
    pc.remember("grizzly");
    pc
}

/// Epic's part of a change undoes itself if it fails, before the job writes the earlier login again.
#[test]
fn a_failed_change_of_epic_undoes_itself() {
    let key = "Epic Games";
    let ready = just_signed_in(sample(key));
    let fails = |number: &u32| {
        let (pc, number, mut count) = (ready.copied(), *number, 0);
        pc.before_each_change(move |_| {
            count += 1;
            if count == number {
                return Err(Error::unexpected("made-up failure"));
            }
            Ok(())
        });
        let installed = Installed {
            key,
            recipe: CATALOG.recipe(key).unwrap(),
            folder: "",
            system: &*pc.system,
        };
        let done = installed.session().unwrap().replace(None);
        change_freely();
        if done.is_ok() {
            return false;
        }
        assert_eq!(pc.differences_after_cancel("grizzly"), "", "{number}");
        assert_eq!(pc.unfinished(), [""; 0], "{number}");
        true
    };
    assert!((1..).take_while(fails).count() > 3);
}

/// How the interrupted job was undone. Nothing if there was none.
fn put_back(pc: &mut Pc) -> Option<String> {
    let note = pc.jobs.interrupted().unwrap()?;
    let mut done = pc.run(Task::PutBack);
    // Nobody has used the launcher. The app asks only if it was open already.
    if note.opened && done == "Interrupted, then PutBack" {
        done = pc.run_with(Task::PutBack, &[Problem::Interrupted]);
    }
    let is_back = done == "put back grizzly" || note.opened && done == "AlreadySignedIn";
    assert!(is_back, "{}: {done}", pc.sample.key);
    Some(done)
}

/// False if the job has fewer changes.
fn fails_once(ready: &Pc, job: Job, number: u32, crashes: bool) -> bool {
    let mut pc = ready.copied();
    let task = job(&mut pc);
    let is_add = matches!(task, Task::Add { .. });
    let what = Rc::new(RefCell::new(String::new()));
    let (seen, mut count) = (what.clone(), 0);
    pc.before_each_change(move |change| {
        count += 1;
        if count != number {
            return Ok(());
        }
        change.clone_into(&mut seen.borrow_mut());
        if crashes {
            std::panic::resume_unwind(Box::new("a crash on purpose"));
        }
        Err(Error::unexpected("made-up failure"))
    });
    let done = pc.run(task);
    change_freely();
    if what.borrow().is_empty() {
        return false;
    }
    let what = what.borrow();
    let key = pc.sample.key;
    let case = format!("{key}, {what} ({number}), crashes: {crashes}: {done}");
    pc.close_launcher();
    let [user, other] = match &*done {
        "switched to coyote" | "DidNotStart, then Open" if !is_add => ["coyote", "grizzly"],
        "SwitchFailed" => ["grizzly", "coyote"],
        "Cancelled" if is_add => ["grizzly", "coyote"],
        _ => panic!("{case}"),
    };
    assert_eq!(pc.damage(user), "", "{case}");
    if what.contains(".raswitcher-") {
        // What was moved aside could not be deleted. The next job does that.
        let done = pc.switch_to(other);
        assert_eq!(done, format!("switched to {other}"), "{case}");
        pc.close_launcher();
        assert_eq!(pc.damage(other), "", "{case}");
    }
    assert_eq!(pc.unfinished(), [""; 0], "{case}");
    true
}

/// The app is ended before every single change. Until the last one, the launcher does not name an
/// account, or its login is whole. The next start of the app brings the earlier account back.
#[test]
fn an_app_that_is_ended_never_leaves_half_a_login_with_a_name() {
    for_each(|sample| {
        let ready = just_signed_in(sample);
        for job in [SWITCH, ADD] {
            let mut pc = ready.copied();
            let task = job(&mut pc);
            let copies = pc.copies_before_each_change();
            pc.run(task);
            change_freely();
            let copies = std::mem::take(&mut *copies.lock().unwrap());
            let mut repaired = Vec::new();
            for (number, (change, copy)) in copies.into_iter().enumerate() {
                let case = format!("{}, {change} ({number})", sample.key);
                let mut pc = ready.started_from(copy);
                is_repaired(&mut pc, &case);
                // The next jobs only read this. They have to work once for each different state.
                let state = pc.everything();
                if !repaired.contains(&state) {
                    can_still_switch(&mut pc, &case);
                    repaired.push(state);
                }
            }
        }
    });
}

fn is_repaired(pc: &mut Pc, case: &str) {
    pc.close_launcher();
    let state = pc.state();
    let names = pc.signed_in();
    if let SignedIn::Account(known) = &names
        && !pc.launchers[0].can_name_half_a_login()
    {
        assert_eq!(known.id, pc.id(&state), "{case}: {state}");
    }
    if let Some(done) = put_back(pc) {
        pc.close_launcher();
        assert_eq!(pc.damage("grizzly"), "", "{case}: {done}");
        assert_eq!(pc.unfinished(), [""; 0], "{case}");
    } else {
        // The job was done, except for deleting what is aside. The next job does that.
        assert_eq!(pc.run(Task::PutBack), "nothing", "{case}");
        assert!(["grizzly", "coyote"].contains(&&*state), "{case}: {state}");
    }
}

fn can_still_switch(pc: &mut Pc, case: &str) {
    for user in ["coyote", "grizzly"] {
        assert_eq!(pc.switch_to(user), format!("switched to {user}"), "{case}");
        pc.close_launcher();
        assert_eq!(pc.differences(user), "", "{case}");
        assert_eq!(pc.unfinished(), [""; 0], "{case}");
    }
}

/// The user signs in by hand before the app starts again. Nobody may undo that without a question.
#[test]
fn a_sign_in_after_a_cut_off_job_is_noticed() {
    for_each(|sample| {
        let key = sample.key;
        let ready = Pc::with_two_accounts(sample);
        let mut pc = ready.copied();
        let task = pc.switch_task("coyote");
        let copies = pc.copies_before_each_change();
        pc.run(task);
        change_freely();
        let copies = std::mem::take(&mut *copies.lock().unwrap());
        let mut asked = 0;
        for (change, copy) in copies {
            let mut pc = ready.started_from(copy);
            if pc.jobs.interrupted().unwrap().is_none() {
                continue;
            }
            pc.system.pass(Duration::from_secs(60));
            pc.sign_in("jellyfish");
            let before = pc.snapshot();
            let done = pc.run(Task::PutBack);
            let case = format!("{key}, {change}: {done}");
            assert_eq!(pc.snapshot().differences(&before), "", "{case}");
            // The app's own ID file still names the earlier account until the first change. The app
            // cannot see a sign-in by hand then, and leaves the login alone.
            if asked == 0 && has_own_id(key) && done == "AlreadySignedIn" {
                continue;
            }
            assert_eq!(done, "Interrupted, then PutBack", "{case}");
            assert_eq!(pc.run(Task::LeaveIt), "nothing", "{case}");
            asked += 1;
        }
        assert!(asked > 2, "{key}");
    });
}

fn has_own_id(key: &str) -> bool {
    CATALOG.recipe(key).unwrap().unique_id_method == "CREATE_ID_FILE"
}

#[test]
fn the_saved_login_has_no_unfinished_files() {
    for_each(|sample| {
        let key = sample.key;
        let mut pc = Pc::with_two_accounts(sample);
        let left = pc.leave_unfinished_files();
        assert_eq!(pc.unfinished().len(), left, "{key}");
        assert_eq!(pc.switch_to("coyote"), "switched to coyote", "{key}");
        assert_eq!(pc.unfinished(), [""; 0], "{key}");
        let saved = pc.files_in_the_saved_login("grizzly");
        let is_unfinished = |name: &String| name.contains(".raswitcher-");
        assert!(!saved.iter().any(is_unfinished), "{key}: {saved:?}");
    });
}

/// The service of a launcher has files of the login open, so it stops for the switch.
#[test]
fn a_service_runs_again_after_every_job() {
    for_each(|sample| {
        let Some((service, _)) = sample.service else {
            return;
        };
        let key = sample.key;
        let mut pc = Pc::with_two_accounts(sample);
        pc.run_the_service();
        let task = pc.switch_task("coyote");
        assert_eq!(pc.run(task.clone()), "NeedsAdministrator", "{key}");
        assert_eq!(pc.differences("grizzly"), "", "{key}");

        pc.system.set_rights(true, true);
        for fails in [true, false] {
            if fails {
                let mut changes = 0;
                pc.before_each_change(move |_| {
                    changes += 1;
                    if changes == 4 {
                        return Err(Error::unexpected("made-up failure"));
                    }
                    Ok(())
                });
            }
            let done = pc.run(task.clone());
            change_freely();
            pc.close_launcher();
            let (words, user) = if fails {
                ("SwitchFailed", "grizzly")
            } else {
                ("switched to coyote", "coyote")
            };
            assert_eq!(done, words, "{key}");
            assert_eq!(pc.differences(user), "", "{key}");
            let state = pc.system.service(service).unwrap();
            assert_eq!(state, ServiceState::Running, "{key}, fails: {fails}");
        }
    });
}

#[test]
fn what_stops_a_switch_comes_before_the_first_change() {
    type Prepare = fn(&Pc);
    let problems: [(&str, Prepare); 2] = [
        ("DiskFull", |pc| pc.system.set_free_space(10)),
        ("LoginUnusable", |pc| pc.damage_the_saved_login("coyote")),
    ];
    for_each(|sample| {
        let key = sample.key;
        // Magic Arena and Albion Online have only values in the registry.
        let has_files = sample
            .login
            .iter()
            .any(|(place, _)| !place.starts_with("REG:"));
        let ready = Pc::with_two_accounts(sample);
        for (problem, prepare) in problems {
            if problem == "DiskFull" && !has_files {
                continue;
            }
            let mut pc = ready.copied();
            prepare(&pc);
            assert_eq!(pc.switch_to("coyote"), problem, "{key}");
            assert_eq!(pc.differences("grizzly"), "", "{key}, {problem}");
        }

        let mut pc = ready.copied();
        pc.open_for_another_user();
        let shares = sample.login.iter().any(|(place, _)| {
            place.contains("%ProgramData%") || place.contains("%Platform_Folder%")
        });
        let expected = if shares {
            "OpenForOtherUser"
        } else {
            "switched to coyote"
        };
        assert_eq!(pc.switch_to("coyote"), expected, "{key}");
    });
}

fn sample(key: &str) -> &'static Sample {
    SAMPLES.iter().find(|sample| sample.key == key).unwrap()
}

/// The owner has decided this differently from TcNo.
#[test]
fn an_empty_registry_value_stays_and_a_missing_one_is_deleted() {
    const NAME: &str = "login.accountname_h1930415854";
    const HASH: &str = "login.hash_h1501923354";
    let albion = r"Software\Sandbox Interactive GmbH\Albion Online Client";
    let albion = Key::new(Hive::CurrentUser, albion);
    let mut pc = Pc::with_two_accounts(sample("Albion Online"));
    for empty in [Value::Text(String::new()), Value::Binary(Vec::new())] {
        pc.system.set_value(&albion, NAME, &empty).unwrap();
        pc.system.delete_value(&albion, HASH).unwrap();
        pc.remember("grizzly");
        // Coyote has a hash, but no name.
        for user in ["coyote", "grizzly", "coyote", "grizzly"] {
            assert_eq!(pc.switch_to(user), format!("switched to {user}"));
            pc.close_launcher();
            assert_eq!(pc.differences(user), "", "{empty:?}");
        }
    }
}

#[test]
fn the_newer_settings_of_riot_name_the_account() {
    let pc = Pc::with_two_accounts(sample("Riot Games"));
    let file = |name: &str| {
        let folder = pc.system.folder(Folder::Local).unwrap();
        folder.join("Riot Games/Riot Client/Data").join(name)
    };
    let files = [
        "RiotGamesPrivateSettings.yaml",
        "RiotClientPrivateSettings.yaml",
    ]
    .map(file);
    let id = |pc: &Pc| match pc.signed_in() {
        SignedIn::Account(known) => known.id,
        other => panic!("{other:?}"),
    };
    assert_eq!(id(&pc), id_of("grizzly"));
    let newer = files[0].metadata().unwrap().modified().unwrap() + Duration::from_secs(1);
    let older = File::options().write(true).open(&files[1]).unwrap();
    older.set_modified(newer).unwrap();
    drop(older);
    assert_eq!(id(&pc), id_of("jellyfish"));
}

/// Both are read while the login is saved, because later the launcher's files belong to another
/// account.
#[test]
fn the_name_and_the_picture_come_with_the_login() {
    let pc = Pc::with_two_accounts(sample("Discord"));
    for user in ["grizzly", "coyote"] {
        let account = pc.account(user);
        assert_eq!(account.name, user);
        let picture = format!(
            "https://cdn.discordapp.com/avatars/{}/{user}-1.webp",
            id_of(user)
        );
        assert_eq!(account.picture_url, picture);
    }
}

/// The client is asked before it is closed, and only for the account that is signed in.
#[test]
fn the_open_riot_client_names_the_picture() {
    for (answers_for, picture) in [
        (
            "coyote",
            "https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/default/v1/profile-icons/29.jpg",
        ),
        ("jellyfish", ""),
    ] {
        let mut pc = Pc::with_two_accounts(sample("Riot Games"));
        assert_eq!(pc.switch_to("coyote"), "switched to coyote");
        assert_eq!(pc.account("coyote").name, "coyote#EUW");
        let folder = pc.system.folder(Folder::Local).unwrap();
        let lockfile = folder.join("Riot Games/Riot Client/Config/lockfile");
        std::fs::write(&lockfile, "Riot Client:1:50001:secret:https").unwrap();
        let answer = format!(r#"{{"puuid":"{}","icon":29}}"#, id_of(answers_for));
        let address = "https://127.0.0.1:50001/chat/v1/me";
        pc.system.answer(address, answer);
        // The client deletes it when it ends.
        pc.system.before(Call::Close, move |_| {
            let _ = std::fs::remove_file(&lockfile);
            Ok(())
        });
        assert_eq!(pc.switch_to("grizzly"), "switched to grizzly");
        assert_eq!(pc.account("coyote").picture_url, picture);
        assert_eq!(pc.system.asked(), [address]);
    }
}

/// Where GOG Galaxy keeps the picture of this account.
fn picture_of_gog(pc: &Pc, user: &str) -> PathBuf {
    let shared = pc.system.folder(Folder::ProgramData).unwrap();
    let folder = shared.join("GOG.com/Galaxy/webcache").join(id_of(user));
    folder.join("user/picture.jpg")
}

fn write_picture(place: &Path, color: [u8; 3]) {
    std::fs::create_dir_all(place.parent().unwrap()).unwrap();
    RgbImage::from_pixel(64, 64, Rgb(color))
        .save(place)
        .unwrap();
}

/// The color of the copy, or nothing if there is none.
fn copied_color(pc: &Pc, user: &str) -> Option<[u8; 3]> {
    let copy = pc.jobs.picture("GOG Galaxy", &pc.account(user).file, false);
    let picture = image::open(copy).ok()?.into_rgb8();
    // JPEG changes the colors a little.
    Some(picture.get_pixel(128, 128).0.map(|part| part / 128 * 255))
}

#[test]
fn the_picture_on_the_pc_is_copied_with_the_login() {
    const RED: [u8; 3] = [255, 0, 0];
    const BLUE: [u8; 3] = [0, 0, 255];
    let mut pc = Pc::new(sample("GOG Galaxy"));
    let pictures = Pictures::new(&pc.app());
    pc.use_pictures(pictures.waiting_at_most(Duration::from_secs(60)));
    write_picture(&picture_of_gog(&pc, "coyote"), RED);
    let mut pc = pc.and_two_accounts();
    assert_eq!(copied_color(&pc, "coyote"), Some(RED));
    assert_eq!(copied_color(&pc, "grizzly"), None);

    // The user has chosen another one for Coyote, and Coyote changes the one in the launcher.
    let coyote = pc.account("coyote");
    let own = pc.jobs.picture("GOG Galaxy", &coyote.file, true);
    fsutil::write(&own, b"chosen").unwrap();
    assert_eq!(pc.switch_to("coyote"), "switched to coyote");
    write_picture(&picture_of_gog(&pc, "coyote"), BLUE);
    assert_eq!(pc.switch_to("grizzly"), "switched to grizzly");
    assert_eq!(copied_color(&pc, "coyote"), Some(BLUE));
    assert_eq!(std::fs::read(&own).unwrap(), b"chosen");

    // A launcher that has no picture at the moment does not take the copy away.
    assert_eq!(pc.switch_to("coyote"), "switched to coyote");
    std::fs::remove_file(picture_of_gog(&pc, "coyote")).unwrap();
    assert_eq!(pc.switch_to("grizzly"), "switched to grizzly");
    assert_eq!(copied_color(&pc, "coyote"), Some(BLUE));

    let copy = pc.jobs.picture("GOG Galaxy", &coyote.file, false);
    assert!(copy.exists());
    pc.run(Task::Remove {
        launcher: "GOG Galaxy".into(),
        account: coyote.id,
    });
    assert!(!copy.exists() && !own.exists());
}

#[test]
fn a_picture_that_cannot_be_copied_never_harms_the_login() {
    type Spoil = fn(&mut Pc);
    let picture = |pc: &Pc| picture_of_gog(pc, "coyote");
    let cases: [(&str, Spoil); 4] = [
        ("damaged", |pc| {
            let picture = picture_of_gog(pc, "coyote");
            std::fs::write(picture, b"no picture").unwrap();
        }),
        ("too large", |pc| {
            let picture = File::options()
                .write(true)
                .open(picture_of_gog(pc, "coyote"));
            picture.unwrap().set_len(MAX_BYTES + 1).unwrap();
        }),
        ("a crash", |pc| {
            let app = pc.app();
            pc.use_pictures(Pictures::converted_by(&app, |_| panic!("a crash")));
        }),
        ("no folder", |pc| {
            std::fs::create_dir_all(pc.app()).unwrap();
            std::fs::write(pc.app().join("Pictures"), b"a file").unwrap();
        }),
    ];
    for (name, spoil) in cases {
        let mut pc = Pc::new(sample("GOG Galaxy"));
        write_picture(&picture(&pc), [255, 0, 0]);
        spoil(&mut pc);
        let mut pc = pc.and_two_accounts();
        for user in ["coyote", "grizzly", "coyote"] {
            assert_eq!(pc.switch_to(user), format!("switched to {user}"), "{name}");
            pc.close_launcher();
            assert_eq!(pc.differences(user), "", "{name}");
        }
        assert_eq!(copied_color(&pc, "coyote"), None, "{name}");
    }
}
