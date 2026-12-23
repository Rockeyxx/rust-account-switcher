//! Steam as a launcher, on a made-up PC: the list, switching, adding and removing accounts, the end
//! of their logins, and what can go wrong with a real Steam.

#[path = "shared/log_sample.rs"]
mod log_sample;
#[path = "steam/pc.rs"]
mod pc;
#[path = "steam/wishes.rs"]
mod wishes;
#[path = "steam/renew.rs"]
mod renew;

use std::fs;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pc::{
    COYOTE, GRIZZLY, JELLYFISH, Pc, STEAM, app_folder, auto_login, copy, local_vdf, lock, log, row,
    save_login, sign_in, steam_folder, users, write,
};
use raswitcher_core::accounts::EndsFrom;
use raswitcher_core::dates::days_left;
use raswitcher_core::error::Problem;
use raswitcher_core::jobs::{Request, Task};
use raswitcher_core::launcher::{Picture, Progress, SignedIn, Step};
use raswitcher_core::os::fake::{Call, Closing, Fake, Running};
use raswitcher_core::os::{Clock, Owner, Registry, Screen, Value};
use raswitcher_core::steam::root;

const LOCKED: i32 = if cfg!(windows) { 32 } else { 16 };

fn switch_with(id: &str, answers: &[Problem]) -> Request {
    let mut request = Request::new(Task::Switch {
        launcher: STEAM.into(),
        account: id.into(),
        wish: None,
    });
    for answer in answers {
        request.answers.agree(answer.clone());
    }
    request
}

// Switching

#[test]
fn a_switch_changes_only_which_account_is_selected() {
    let mut pc = Pc::new();
    let config = steam_folder(&pc.fake).join("config").join("config.vdf");
    let chooser = |value| format!("\"a\"\n{{\n\t\"AlwaysShowUserChooser\"\t\t\"{value}\"\n}}\n");
    write(&pc.fake, &config, &chooser(1));
    let (before, logins) = (pc.list_text(), pc.read(&local_vdf(&pc.fake)));

    assert_eq!(pc.switch_to(COYOTE), "switched to coyote");
    assert_eq!(pc.selected(), "coyote");
    assert!(pc.is_open());
    let (grizzly, coyote) = before.split_at(before.find(COYOTE).unwrap());
    let grizzly = grizzly.replace("\"MostRecent\"\t\t\"1\"", "\"MostRecent\"\t\t\"0\"");
    let coyote = coyote.replace("\"MostRecent\"\t\t\"0\"", "\"MostRecent\"\t\t\"1\"");
    let coyote = coyote.replace("\n\t}", "\n\t\t\"AutoLogin\"\t\t\"1\"\n\t}");
    assert_eq!(pc.list_text(), grizzly + &coyote);
    assert_eq!(pc.read(&local_vdf(&pc.fake)), logins);
    assert_eq!(pc.read(&config), chooser(0));
    let remember = pc.fake.value(&root::key(), "RememberPassword").unwrap();
    assert_eq!(remember, Some(Value::Dword(1)));
    assert_eq!(pc.listed(), ["coyote", "grizzly"]);

    assert_eq!(pc.switch_to(GRIZZLY), "switched to grizzly");
    assert_eq!(pc.selected(), "grizzly");
}

#[test]
fn a_closed_steam_is_not_closed_again() {
    let mut pc = Pc::new();
    pc.steam_closes();
    pc.fake.before(Call::Close, |_| panic!("nothing runs"));
    // A game that has crashed can leave its number behind.
    let game = Value::Dword(440);
    pc.fake
        .set_value(&root::key(), "RunningAppID", &game)
        .unwrap();
    pc.fake.set_screen(Screen::Full, Duration::ZERO);
    assert_eq!(pc.switch_to(COYOTE), "switched to coyote");
}

#[test]
fn what_stops_a_switch_changes_nothing() {
    type Case = (&'static str, fn(&Pc));
    let cases: [Case; 8] = [
        ("OpenForOtherUser", |pc| {
            pc.runs_instead(|steam| steam.owner = Owner::OtherUser);
        }),
        ("RunsAsAdministrator", |pc| {
            let mut helper = Running::new(steam_folder(&pc.fake).join("steamwebhelper.exe"));
            helper.elevated = true;
            pc.fake.run(helper);
        }),
        ("DidNotClose", |pc| {
            pc.runs_instead(|steam| steam.closing = Closing::Never);
        }),
        ("GameRuns", |pc| {
            let game = Value::Dword(440);
            pc.fake
                .set_value(&root::key(), "RunningAppID", &game)
                .unwrap();
        }),
        ("FullScreen", |pc| {
            pc.fake.set_screen(Screen::Full, Duration::ZERO);
        }),
        // The login of the target is gone.
        ("LoginUnusable", |pc| {
            let path = local_vdf(&pc.fake);
            write(&pc.fake, &path, "");
            save_login(&pc.fake, "x");
            fs::remove_file(&path).unwrap();
            save_login(&pc.fake, "grizzly");
        }),
        ("AccountListUnreadable", |pc| {
            write(&pc.fake, &pc.list_file(), "\"users\" {");
        }),
        ("LauncherNotFound", |pc| {
            fs::remove_file(steam_folder(&pc.fake).join("steam.exe")).unwrap();
        }),
    ];
    for (problem, happens) in cases {
        let mut pc = Pc::new();
        let _ = fs::remove_file(pc.list_file().with_extension("vdf_last"));
        happens(&pc);
        let (list, starts) = (pc.list_text(), pc.starts());
        assert_eq!(pc.switch_to(COYOTE), problem);
        assert_eq!(pc.list_text(), list, "{problem}");
        assert_eq!(auto_login(&pc.fake).unwrap(), "grizzly", "{problem}");
        assert!(pc.is_open(), "{problem}");
        assert_eq!(pc.starts(), starts, "{problem}");
        let checked = problem == "DidNotClose" || *lock(&pc.shown.steps) == [Step::Checking];
        assert!(checked, "{problem} has to be found before Steam closes");
    }
}

#[test]
fn the_user_can_switch_while_a_game_runs() {
    let mut pc = Pc::new();
    let game = Value::Dword(440);
    pc.fake
        .set_value(&root::key(), "RunningAppID", &game)
        .unwrap();
    let request = switch_with(COYOTE, &[Problem::GameRuns]);
    assert_eq!(pc.request(&request), "switched to coyote");
}

#[test]
fn a_steam_that_ignores_the_command_is_ended() {
    let mut pc = Pc::new();
    pc.runs_instead(|steam| steam.closing = Closing::Ignores);
    assert_eq!(pc.switch_to(COYOTE), "switched to coyote");
}

#[test]
fn a_failure_while_writing_puts_the_previous_account_back() {
    let mut pc = Pc::new();
    pc.fake.fail(Call::SetValue, 1, LOCKED);
    assert_eq!(pc.switch_to(COYOTE), "SwitchFailed");
    assert_eq!(pc.selected(), "grizzly");
    pc.pass(20);
    assert!(pc.is_open());
    // The user has pressed Switch, so Steam comes back with its window.
    assert!(pc.fake.started().last().unwrap().args.is_empty());
}

#[test]
fn a_damaged_list_is_replaced_by_its_backup() {
    let mut pc = Pc::new();
    assert_eq!(pc.switch_to(COYOTE), "switched to coyote");
    write(&pc.fake, &pc.list_file(), "\"users\"\n{\n\t\"7656");
    let backup = pc.list_file().with_extension("vdf_last");
    let good = pc.read(&backup);
    assert_eq!(pc.switch_to(COYOTE), "switched to coyote");
    assert_eq!(pc.selected(), "coyote");
    assert_eq!(pc.listed(), ["coyote", "grizzly"]);
    assert_eq!(pc.read(&backup), good);
}

#[test]
fn an_account_that_steam_has_lost_comes_back() {
    let mut pc = Pc::new();
    let only_grizzly = users(&[row(GRIZZLY, "grizzly", "Grizzly", true, true)]);
    write(&pc.fake, &pc.list_file(), &only_grizzly);
    assert_eq!(pc.listed(), ["grizzly", "coyote"]);
    assert_eq!(pc.switch_to(COYOTE), "switched to coyote");
    assert_eq!(pc.selected(), "coyote");
    assert_eq!(pc.row(COYOTE).name, "Coy\"ote\" \\ 水母 🪼");
}

// Steam's own behavior

fn update_begins(fake: &Fake) {
    log(
        fake,
        "bootstrap_log.txt",
        "Downloading update (0 of 9 KB)...",
    );
}

fn update_ends(fake: &Fake) {
    log(
        fake,
        "bootstrap_log.txt",
        "Update complete, launching Steam...",
    );
}

#[test]
fn an_update_of_steam_is_not_interrupted() {
    let mut pc = Pc::new();
    update_begins(&pc.fake);
    pc.after(300, update_ends);
    let begin = pc.fake.now();
    assert_eq!(pc.switch_to(COYOTE), "switched to coyote");
    assert!((pc.fake.now() - begin).whole_seconds() >= 300);
    let steps = [
        Step::Checking,
        Step::Closing,
        Step::WaitingForUpdate,
        Step::Closing,
    ];
    assert_eq!(lock(&pc.shown.steps)[..4], steps);

    update_begins(&pc.fake);
    pc.cancel_after(60);
    assert_eq!(pc.switch_to(GRIZZLY), "Cancelled");
    assert_eq!(pc.selected(), "coyote");
    assert!(pc.is_open());

    // Without a running Steam, nothing can be interrupted.
    pc.steam_closes();
    assert_eq!(pc.switch_to(GRIZZLY), "switched to grizzly");
}

#[test]
fn a_steam_that_starts_again_for_its_update_is_not_interrupted() {
    let mut pc = Pc::new();
    update_begins(&pc.fake);
    pc.after(30, |fake| fake.end("steam.exe"));
    let steam = steam_folder(&pc.fake).join("steam.exe");
    pc.fake.after(Duration::from_secs(34), move |fake| {
        fake.run(Running::new(steam));
    });
    pc.after(90, update_ends);
    let begin = pc.fake.now();
    assert_eq!(pc.switch_to(COYOTE), "switched to coyote");
    assert!((pc.fake.now() - begin).whole_seconds() >= 90);
}

#[test]
fn cancel_at_the_end_of_an_update_still_counts() {
    let mut pc = Pc::new();
    update_begins(&pc.fake);
    pc.cancel_after(60);
    pc.after(60, update_ends);
    assert_eq!(pc.switch_to(COYOTE), "Cancelled");
    assert_eq!(pc.selected(), "grizzly");
}

#[test]
fn an_update_that_breaks_off_does_not_hold_the_app_up() {
    // Steam ends in the middle of it, after the switch.
    let mut pc = Pc::new();
    lock(&pc.plan).offline = true;
    pc.fake.on_start("steam.exe", |fake| {
        update_begins(fake);
        fake.after(Duration::from_secs(100), |fake| fake.end("steam.exe"));
        Ok(())
    });
    let begin = pc.fake.now();
    assert_eq!(pc.switch_to(COYOTE), "switched to coyote, not confirmed");
    let waited = (pc.fake.now() - begin).whole_seconds();
    assert!((159..=161).contains(&waited), "{waited}");

    // Steam stays open, and the user has pressed Cancel during a sign-in. On the way back they
    // cannot press it again.
    let mut pc = Pc::new();
    pc.after(30, update_begins);
    pc.cancel_after(60);
    let begin = pc.fake.now();
    let before = pc.starts();
    assert_eq!(pc.add(), "PreviousNotPutBack, then PutBack");
    assert_eq!(pc.starts(), before + 1, "only for the sign-in");
    let waited = (pc.fake.now() - begin).whole_seconds();
    assert!((660..=662).contains(&waited), "{waited}");
    assert!(pc.is_open(), "it is not closed during an update");
    update_ends(&pc.fake);
    let mut again = Request::new(Task::PutBack);
    again.answers.agree(Problem::Interrupted);
    assert_eq!(pc.request(&again), "put back grizzly");
    assert_eq!(pc.selected(), "grizzly");
}

#[test]
fn a_steam_that_another_windows_user_starts_meanwhile_stops_the_switch() {
    let mut pc = Pc::new();
    update_begins(&pc.fake);
    pc.after(60, |fake| {
        let mut steam = Running::new(steam_folder(fake).join("steam.exe"));
        steam.owner = Owner::OtherUser;
        fake.run(steam);
        update_ends(fake);
    });
    pc.fake.before(Call::Close, |_| panic!("it stays open"));
    let (list, starts) = (pc.list_text(), pc.starts());
    assert_eq!(pc.switch_to(COYOTE), "OpenForOtherUser");
    assert_eq!(pc.starts(), starts);
    assert_eq!(pc.list_text(), list);
    assert_eq!(auto_login(&pc.fake).unwrap(), "grizzly");
}

#[test]
fn an_update_after_the_start_does_not_count_for_the_time_limit() {
    let mut pc = Pc::new();
    lock(&pc.plan).offline = true;
    pc.fake.on_start("steam.exe", |fake| {
        update_begins(fake);
        fake.after(Duration::from_secs(200), update_ends);
        fake.after(Duration::from_secs(250), |fake| {
            sign_in(fake, COYOTE, true);
        });
        Ok(())
    });
    assert_eq!(pc.switch_to(COYOTE), "switched to coyote");
    let steps = lock(&pc.shown.steps).clone();
    let end = [Step::Confirming, Step::WaitingForUpdate, Step::Confirming];
    assert!(steps.ends_with(&end), "{steps:?}");
}

#[test]
fn a_steam_without_internet_is_not_confirmed() {
    let mut pc = Pc::new();
    lock(&pc.plan).offline = true;
    let begin = pc.fake.now();
    assert_eq!(pc.switch_to(COYOTE), "switched to coyote, not confirmed");
    assert_eq!((pc.fake.now() - begin).whole_seconds(), 60);
    assert_eq!(pc.selected(), "coyote");
}

#[test]
fn a_steam_that_vanishes_is_started_once_more() {
    let mut pc = Pc::new();
    lock(&pc.plan).vanishes = 1;
    let before = pc.starts();
    assert_eq!(pc.switch_to(COYOTE), "switched to coyote");
    assert_eq!(pc.starts(), before + 2);

    lock(&pc.plan).vanishes = 5;
    let before = pc.starts();
    assert_eq!(pc.switch_to(GRIZZLY), "DidNotStart, then Open");
    assert_eq!(pc.starts(), before + 2);
    assert_eq!(pc.selected(), "grizzly");
}

#[test]
fn a_steam_that_vanishes_later_is_started_again_only_by_the_watch() {
    // It ends 3 seconds after the start, and nobody has signed in yet.
    let mut pc = Pc::new();
    let mut first = true;
    pc.fake.on_start("steam.exe", move |fake| {
        if std::mem::take(&mut first) {
            fake.after(Duration::from_secs(3), |f| f.end("steam.exe"));
        }
        Ok(())
    });
    let before = pc.starts();
    assert_eq!(pc.switch_to(COYOTE), "switched to coyote");
    assert_eq!(pc.starts(), before + 2);

    // After the switch the user closes Steam, and it stays closed.
    pc.steam_closes();
    let before = pc.starts();
    pc.pass(60);
    pc.listed();
    assert_eq!(pc.starts(), before);
}

#[test]
fn a_steam_that_vanishes_on_the_way_back_is_started_again() {
    let mut pc = Pc::new();
    pc.fake.fail(Call::SetValue, 1, LOCKED);
    lock(&pc.plan).vanishes = 1;
    assert_eq!(pc.switch_to(COYOTE), "SwitchFailed");
    assert!(pc.is_open());
    assert_eq!(pc.selected(), "grizzly");
}

#[test]
fn a_steam_that_vanishes_later_on_the_way_back_is_started_again() {
    let mut pc = Pc::new();
    pc.fake.fail(Call::SetValue, 1, LOCKED);
    let mut first = true;
    pc.fake.on_start("steam.exe", move |fake| {
        if std::mem::take(&mut first) {
            fake.after(Duration::from_secs(3), |f| f.end("steam.exe"));
        }
        Ok(())
    });
    assert_eq!(pc.switch_to(COYOTE), "SwitchFailed");
    pc.pass(20);
    assert!(pc.is_open());
}

#[test]
fn a_slow_steam_that_vanishes_after_it_appeared_is_started_again() {
    let mut pc = Pc::new();
    lock(&pc.plan).offline = true;
    let mut starts = 0;
    pc.fake.on_start("steam.exe", move |fake| {
        starts += 1;
        if starts > 2 {
            return Ok(());
        }
        // The first one appears after 13 seconds and ends after 20. The second one hands over to it.
        fake.end("steam.exe");
        if starts == 1 {
            let steam = Running::new(steam_folder(fake).join("steam.exe"));
            fake.after(Duration::from_secs(13), |fake| {
                fake.run(steam);
            });
            fake.after(Duration::from_secs(20), |fake| fake.end("steam.exe"));
        }
        Ok(())
    });
    let before = pc.starts();
    assert_eq!(pc.switch_to(COYOTE), "switched to coyote, not confirmed");
    assert_eq!(pc.starts(), before + 3);
    assert!(pc.fake.started().iter().all(|start| !start.hidden));
}

#[test]
fn a_logon_of_another_account_confirms_nothing() {
    let mut pc = Pc::new();
    lock(&pc.plan).offline = true;
    pc.after(20, |fake| {
        let line = "[Logged On, 4, 1] [U:1:1] RecvMsgClientLogOnResponse() : processing complete";
        log(fake, "connection_log.txt", line);
    });
    assert_eq!(pc.switch_to(COYOTE), "switched to coyote, not confirmed");
}

#[test]
fn a_switch_works_without_readable_logs() {
    let mut pc = Pc::new();
    let logs = steam_folder(&pc.fake).join("logs");
    fs::remove_dir_all(&logs).unwrap();
    // A folder with the name of the log cannot be read as a file.
    fs::create_dir_all(logs.join("connection_log.txt")).unwrap();
    lock(&pc.plan).offline = true;
    assert_eq!(pc.switch_to(COYOTE), "switched to coyote, not confirmed");
    assert_eq!(pc.selected(), "coyote");
    assert!(!lock(&pc.shown.steps).contains(&Step::WaitingForUpdate));
}

#[test]
fn a_locked_setting_for_the_chooser_does_not_stop_a_switch() {
    let mut pc = Pc::new();
    let config = steam_folder(&pc.fake).join("config").join("config.vdf");
    fs::create_dir_all(&config).unwrap();
    assert_eq!(pc.switch_to(COYOTE), "switched to coyote");
    assert_eq!(pc.selected(), "coyote");
}

// Signing in

#[test]
fn a_new_account_is_noticed_and_the_others_stay() {
    for (remember, ends) in [(true, ""), (false, ", for 30 days")] {
        let mut pc = Pc::new();
        pc.after(40, move |fake| {
            assert_eq!(auto_login(fake), None, "Steam has to ask for a sign-in");
            sign_in(fake, JELLYFISH, remember);
        });
        assert_eq!(pc.add(), format!("signed in jellyfish{ends}"));
        assert_eq!(pc.selected(), "jellyfish");
        assert_eq!(pc.listed(), ["jellyfish", "grizzly", "coyote"]);
        assert!(
            ["grizzly", "coyote"]
                .iter()
                .all(|login| pc.has_login(login))
        );
        assert!(pc.list_text().contains("\"RememberPassword\"\t\t\"1\""));
        assert_eq!(pc.switch_to(COYOTE), "switched to coyote");
    }
}

#[test]
fn a_sign_in_to_a_known_account_keeps_it_once() {
    let mut pc = Pc::new();
    pc.after(40, |fake| sign_in(fake, COYOTE, true));
    assert_eq!(pc.add(), "signed in coyote, was saved");
    assert_eq!(pc.listed(), ["coyote", "grizzly"]);
}

#[test]
fn cancel_brings_the_earlier_account_back() {
    let mut pc = Pc::new();
    pc.cancel_after(60);
    assert_eq!(pc.add(), "Cancelled");
    assert_eq!(pc.selected(), "grizzly");
    assert!(pc.is_open());
    assert_eq!(pc.listed(), ["grizzly", "coyote"]);
}

#[test]
fn cancel_leaves_nobody_signed_in_if_nobody_was() {
    let mut pc = Pc::new();
    pc.steam_closes();
    let nobody = pc
        .list_text()
        .replace("\"MostRecent\"\t\t\"1\"", "\"MostRecent\"\t\t\"0\"");
    write(&pc.fake, &pc.list_file(), &nobody);
    pc.fake.delete_value(&root::key(), "AutoLoginUser").unwrap();
    pc.cancel_after(60);
    assert_eq!(pc.add(), "Cancelled");
    assert_eq!(pc.selected(), "nobody");
    assert!(!pc.is_open());
}

#[test]
fn a_refused_login_waits_for_a_new_sign_in() {
    let mut pc = Pc::new();
    lock(&pc.plan).refused.insert("coyote");
    pc.after(60, |fake| sign_in(fake, COYOTE, true));
    assert_eq!(pc.switch_to(COYOTE), "signed in coyote, was saved");
    assert_eq!(lock(&pc.shown.steps).last(), Some(&Step::WaitingForSignIn));

    assert_eq!(pc.switch_to(GRIZZLY), "switched to grizzly");
    pc.after(60, |fake| sign_in(fake, JELLYFISH, true));
    assert_eq!(
        pc.switch_to(COYOTE),
        "signed in jellyfish, instead of coyote"
    );
    assert_eq!(pc.row(COYOTE).ends, Some(pc.row(COYOTE).ends.unwrap()));

    pc.cancel_after(60);
    assert_eq!(pc.switch_to(COYOTE), "Cancelled");
    assert_eq!(pc.selected(), "jellyfish");
}

#[test]
fn a_sign_in_that_steam_logs_before_it_is_in_the_list_is_noticed() {
    let mut pc = Pc::new();
    let list = pc.list_text();
    pc.after(40, move |fake| {
        sign_in(fake, JELLYFISH, true);
        let file = steam_folder(fake).join("config").join("loginusers.vdf");
        let full = fs::read_to_string(&file).unwrap();
        write(fake, &file, &list);
        fake.after(Duration::from_secs(5), move |fake| {
            write(fake, &file, &full)
        });
    });
    assert_eq!(pc.add(), "signed in jellyfish");
}

#[test]
fn a_sign_in_counts_although_steam_refuses_another_account_after_it() {
    let refuse = |fake: &Fake, number: u32| {
        let line = format!(
            "[Logged On, 4, 1] [U:1:{number}] RecvMsgClientLogOnResponse() : \
             [I:0:0] 'Access Denied'"
        );
        log(fake, "connection_log.txt", &line);
    };
    let mut pc = Pc::new();
    pc.after(40, move |fake| {
        sign_in(fake, JELLYFISH, true);
        refuse(fake, 2);
    });
    assert_eq!(pc.add(), "signed in jellyfish");

    // The account itself is refused again, so nobody is signed in.
    let mut pc = Pc::new();
    pc.after(40, move |fake| {
        sign_in(fake, JELLYFISH, true);
        refuse(fake, 3);
    });
    pc.cancel_after(90);
    assert_eq!(pc.add(), "Cancelled");
}

#[test]
fn a_login_that_is_gone_goes_on_as_a_sign_in() {
    let mut pc = Pc::new();
    fs::remove_file(local_vdf(&pc.fake)).unwrap();
    save_login(&pc.fake, "grizzly");
    pc.after(40, |fake| sign_in(fake, COYOTE, true));
    let request = switch_with(COYOTE, &[Problem::LoginUnusable]);
    assert_eq!(pc.request(&request), "signed in coyote, was saved");
}

// Removing

#[test]
fn an_account_is_removed_from_a_closed_steam_at_once() {
    let mut pc = Pc::new();
    pc.steam_closes();
    assert_eq!(pc.remove(COYOTE), "nothing");
    assert_eq!(pc.listed(), ["grizzly"]);
    assert!(!pc.list_text().contains(COYOTE));
    assert!(!pc.has_login("coyote") && pc.has_login("grizzly"));
    assert_eq!(pc.selected(), "grizzly");
}

#[test]
fn an_account_removed_while_steam_runs_goes_when_steam_closes() {
    let in_app = |pc: &Pc| {
        let accounts = pc.jobs.accounts.read().unwrap();
        accounts.find(STEAM, COYOTE).is_some()
    };
    let removed = || {
        let mut pc = Pc::new();
        let list = pc.list_text();
        assert_eq!(pc.remove(COYOTE), "nothing");
        assert_eq!(pc.listed(), ["grizzly"]);
        assert_eq!(pc.list_text(), list, "Steam would write it again");
        assert!(in_app(&pc) && pc.has_login("coyote"));
        pc
    };
    let is_gone = |pc: &Pc| !pc.list_text().contains(COYOTE) && !pc.has_login("coyote");

    // The app finds Steam closed.
    let pc = removed();
    pc.steam_closes();
    assert_eq!(pc.listed(), ["grizzly"]);
    assert!(is_gone(&pc) && !in_app(&pc));

    // While another copy of the app does a job, the files have to wait.
    let pc = removed();
    pc.steam_closes();
    pc.fake.set_job_elsewhere(true);
    assert_eq!(pc.listed(), ["grizzly"]);
    assert!(!is_gone(&pc) && in_app(&pc));

    // The next job closes Steam, and it runs again when the list is read.
    let mut pc = removed().app_starts_again();
    pc.after(40, |fake| sign_in(fake, JELLYFISH, true));
    assert_eq!(pc.add(), "signed in jellyfish");
    assert!(is_gone(&pc));
    assert_eq!(pc.listed(), ["jellyfish", "grizzly"]);
    assert!(!in_app(&pc));

    // Somebody has signed in to it since.
    let pc = removed();
    pc.pass(60);
    sign_in(&pc.fake, COYOTE, true);
    assert_eq!(pc.listed(), ["coyote", "grizzly"]);
    pc.steam_closes();
    assert_eq!(pc.listed(), ["coyote", "grizzly"]);
    assert!(!is_gone(&pc));
}

fn removed_while_open() -> Pc {
    let mut pc = Pc::new();
    assert_eq!(pc.remove(COYOTE), "nothing");
    pc
}

#[test]
fn a_removed_account_that_is_used_again_stays() {
    // Steam was offline, so there is no line in its log.
    let pc = removed_while_open();
    let selected = pc
        .list_text()
        .replace("\"MostRecent\"\t\t\"1\"", "\"MostRecent\"\t\t\"0\"");
    let (grizzly, coyote) = selected.split_at(selected.find(COYOTE).unwrap());
    let coyote = coyote.replace("\"MostRecent\"\t\t\"0\"", "\"MostRecent\"\t\t\"1\"");
    write(&pc.fake, &pc.list_file(), &(grizzly.to_owned() + &coyote));
    pc.steam_closes();
    assert_eq!(pc.listed(), ["coyote", "grizzly"]);
    assert!(pc.has_login("coyote"));

    // The sign-in is in the same second as the removal.
    let pc = removed_while_open();
    let list = pc.list_text();
    sign_in(&pc.fake, COYOTE, true);
    write(&pc.fake, &pc.list_file(), &list);
    pc.steam_closes();
    assert_eq!(pc.listed(), ["grizzly", "coyote"]);

    // The app itself switches to it.
    let mut pc = removed_while_open();
    assert_eq!(pc.switch_to(COYOTE), "switched to coyote");
    assert_eq!(pc.listed(), ["coyote", "grizzly"]);
}

#[test]
fn a_steam_that_starts_during_a_removal_does_not_bring_the_account_back() {
    // Steam starts right after the app has found it closed, and later writes its old list again.
    let starts_after_a_look = |pc: &Pc| {
        let mut looks = 0;
        pc.fake.before(Call::Programs, move |fake| {
            looks += 1;
            if looks == 2 {
                fake.run(Running::new(steam_folder(fake).join("steam.exe")));
            }
            Ok(())
        });
    };
    let goes_later = |pc: &Pc, list: &str| {
        write(&pc.fake, &pc.list_file(), list);
        assert_eq!(pc.listed(), ["grizzly"]);
        pc.steam_closes();
        assert_eq!(pc.listed(), ["grizzly"]);
        assert!(!pc.list_text().contains(COYOTE));
    };

    let mut pc = Pc::new();
    let list = pc.list_text();
    pc.steam_closes();
    starts_after_a_look(&pc);
    assert_eq!(pc.remove(COYOTE), "nothing");
    goes_later(&pc, &list);

    let pc = removed_while_open();
    pc.steam_closes();
    starts_after_a_look(&pc);
    let mut saved = pc.jobs.accounts.read().unwrap().of(STEAM).to_vec();
    pc.launchers[0].refresh(&mut saved).unwrap();
    assert!(pc.is_open());
    assert_eq!(saved.len(), 2, "it is still known as removed");
    goes_later(&pc, &list);
}

#[test]
fn a_list_that_was_read_before_a_job_removes_nothing() {
    let pc = removed_while_open();
    pc.steam_closes();
    let mut old = pc.jobs.accounts.read().unwrap().of(STEAM).to_vec();
    pc.jobs
        .accounts
        .change(|accounts| {
            for account in accounts.of_mut(STEAM) {
                account.removed_at = None;
            }
        })
        .unwrap();
    pc.launchers[0].refresh(&mut old).unwrap();
    assert!(pc.list_text().contains(COYOTE) && pc.has_login("coyote"));
}

#[test]
fn a_removal_waits_for_an_interrupted_job() {
    let pc = removed_while_open();
    pc.steam_closes();
    let note = app_folder(&pc.fake).join("switch.json");
    write(&pc.fake, &note, "{}");
    assert_eq!(pc.listed(), ["grizzly"]);
    assert!(pc.list_text().contains(COYOTE) && pc.has_login("coyote"));
    fs::remove_file(note).unwrap();
    assert_eq!(pc.listed(), ["grizzly"]);
    assert!(!pc.list_text().contains(COYOTE) && !pc.has_login("coyote"));
}

#[test]
fn a_removed_account_is_not_forgotten_while_a_part_of_it_is_left() {
    let known = |pc: &Pc| {
        assert_eq!(pc.listed(), ["grizzly"]);
        let accounts = pc.jobs.accounts.read().unwrap();
        accounts.find(STEAM, COYOTE).is_some()
    };
    // Steam's list has lost it, and the file with the logins cannot be read for a moment.
    let pc = removed_while_open();
    pc.steam_closes();
    let only_grizzly = users(&[row(GRIZZLY, "grizzly", "Grizzly", true, true)]);
    write(&pc.fake, &pc.list_file(), &only_grizzly);
    let logins = local_vdf(&pc.fake);
    let aside = logins.with_extension("aside");
    fs::rename(&logins, &aside).unwrap();
    fs::create_dir(&logins).unwrap();
    assert!(known(&pc));
    fs::remove_dir(&logins).unwrap();
    write(&pc.fake, &logins, "\"MachineUserConfigStore\" {");
    assert!(known(&pc), "a damaged file says nothing");
    fs::remove_file(&logins).unwrap();
    fs::rename(&aside, &logins).unwrap();
    assert!(!known(&pc));
    assert!(!pc.has_login("coyote"));

    // Steam runs and has only one of the two parts.
    let pc = removed_while_open();
    write(&pc.fake, &pc.list_file(), &only_grizzly);
    assert!(known(&pc));
    let pc = removed_while_open();
    fs::remove_file(local_vdf(&pc.fake)).unwrap();
    save_login(&pc.fake, "grizzly");
    assert!(known(&pc));
}

#[test]
fn the_last_account_can_be_removed() {
    let mut pc = Pc::new();
    pc.cancel_after(1);
    pc.steam_closes();
    pc.remove(COYOTE);
    let nobody = pc
        .list_text()
        .replace("\"MostRecent\"\t\t\"1\"", "\"MostRecent\"\t\t\"0\"");
    write(&pc.fake, &pc.list_file(), &nobody);
    pc.fake.delete_value(&root::key(), "AutoLoginUser").unwrap();
    pc.remove(GRIZZLY);
    assert!(pc.listed().is_empty());
}

// The end of a login

fn left(pc: &Pc, id: &str) -> Option<u32> {
    days_left(pc.row(id).ends.unwrap(), pc.fake.now())
}

#[test]
fn the_days_left_come_from_steams_log() {
    let mut pc = Pc::new();
    assert_eq!(left(&pc, GRIZZLY), Some(69));
    assert_eq!(pc.row(COYOTE).ends, None);
    lock(&pc.plan)
        .ends
        .insert("coyote", "Sun Dec 27 18:00:03 2026");
    pc.switch_to(COYOTE);
    assert_eq!(left(&pc, COYOTE), Some(5));
    pc.pass(6 * 24 * 3600);
    assert_eq!(left(&pc, COYOTE), None);
}

#[test]
fn steam_renews_a_login_with_59_days_left_and_not_with_60() {
    // The PC is 3 hours ahead of UTC, and the logon is some seconds after 09:00.
    for (ends, days, from) in [
        ("Sat Feb 20 09:30:00 2027", 60, EndsFrom::Logged),
        ("Sat Feb 20 08:30:00 2027", 210, EndsFrom::Counted),
    ] {
        let mut pc = Pc::new();
        let mut plan = lock(&pc.plan);
        plan.ends.insert("coyote", ends);
        plan.renews = true;
        drop(plan);
        pc.switch_to(COYOTE);
        assert_eq!(left(&pc, COYOTE), Some(days), "{ends}");
        assert_eq!(pc.row(COYOTE).ends_from, Some(from), "{ends}");
        // It stays the same the next time, also after a new start of the app.
        let pc = pc.app_starts_again();
        assert_eq!(left(&pc, COYOTE), Some(days), "{ends}");
    }
}

#[test]
fn a_new_account_has_not_ended_before_steam_saves_its_login() {
    for (remember, days) in [(true, 209), (false, 29)] {
        let mut pc = Pc::new();
        pc.after(40, move |fake| {
            let file = local_vdf(fake);
            let before = fs::read_to_string(&file).unwrap();
            sign_in(fake, JELLYFISH, remember);
            let after = fs::read_to_string(&file).unwrap();
            write(fake, &file, &before);
            fake.after(Duration::from_secs(4), move |fake| {
                write(fake, &file, &after);
            });
        });
        pc.add();
        assert_eq!(pc.row(JELLYFISH).ends, None);
        pc.pass(10);
        assert_eq!(left(&pc, JELLYFISH), Some(days));
    }
}

#[test]
fn a_login_without_an_entry_has_ended() {
    let pc = Pc::new();
    pc.pass(60);
    fs::remove_file(local_vdf(&pc.fake)).unwrap();
    assert_eq!(
        left(&pc, GRIZZLY),
        Some(69),
        "nothing is known without the file"
    );
    save_login(&pc.fake, "coyote");
    assert_eq!(left(&pc, GRIZZLY), None);
}

#[test]
fn a_clock_that_was_set_back_does_not_hide_a_sign_in() {
    let mut pc = Pc::new();
    // Lines from yesterday's wrong clock, a few hours ahead.
    let folder = steam_folder(&pc.fake)
        .join("logs")
        .join("connection_log.txt");
    let line = "[2026-12-22 12:00:00] [Logged On, 4, 1] [U:1:2] RecvMsgClientLogOnResponse() : \
                [I:0:0] 'Access Denied'\r\n";
    write(&pc.fake, &folder, &(pc.read(&folder) + line));
    assert_eq!(pc.switch_to(COYOTE), "switched to coyote");
    assert_eq!(left(&pc, COYOTE), Some(69));
}

// The list

#[test]
fn the_launcher_names_the_accounts_with_their_pictures() {
    let pc = Pc::new();
    let pictures = steam_folder(&pc.fake).join("config").join("avatarcache");
    let picture = pictures.join(format!("{COYOTE}.png"));
    write(&pc.fake, &picture, "png");
    let steam = &pc.launchers[0];
    let accounts = steam.accounts().unwrap();
    let pictures: Vec<_> = accounts.iter().map(|a| a.picture.clone()).collect();
    assert_eq!(pictures, [None, Some(Picture::File(picture))]);
    let SignedIn::Account(known) = steam.signed_in().unwrap() else {
        panic!("somebody is signed in");
    };
    assert_eq!((&*known.login, &*known.name), ("grizzly", "Grizzly"));

    // Steam shows its sign-in page if two accounts are marked, unless the registry names one.
    let two = pc
        .list_text()
        .replace("\"MostRecent\"\t\t\"0\"", "\"MostRecent\"\t\t\"1\"");
    write(&pc.fake, &pc.list_file(), &two);
    assert_eq!(steam.signed_in().unwrap(), SignedIn::Account(known));
    pc.fake.delete_value(&root::key(), "AutoLoginUser").unwrap();
    assert_eq!(steam.signed_in().unwrap(), SignedIn::Nobody);
}

#[test]
fn a_new_name_in_steam_is_shown_and_the_label_stays() {
    let pc = Pc::new();
    let label = |a: &mut raswitcher_core::accounts::Accounts| a.set_label(STEAM, COYOTE, "Second");
    pc.jobs.accounts.change(label).unwrap();
    write(
        &pc.fake,
        &pc.list_file(),
        &pc.list_text().replace("Coy", "Boy"),
    );
    let coyote = pc.row(COYOTE);
    assert_eq!(coyote.name, "Boy\"ote\" \\ 水母 🪼");
    assert_eq!(coyote.label, "Second");
}

#[test]
fn without_steam_the_list_shows_what_was_saved() {
    let pc = Pc::new();
    fs::remove_file(steam_folder(&pc.fake).join("steam.exe")).unwrap();
    assert_eq!(pc.listed(), ["grizzly", "coyote"]);
    assert!(pc.launchers[0].accounts().unwrap().is_empty());
    assert!(!pc.launchers[0].is_open().unwrap());
}

// An app that was ended in the middle of a switch

/// Ends the app when it writes the registry, the last thing of a switch.
fn cut_off(mut pc: Pc) -> Pc {
    let mut first = true;
    pc.fake.before(Call::SetValue, move |fake| {
        if std::mem::take(&mut first) {
            let note = app_folder(fake).join("switch.json");
            fs::copy(note, app_folder(fake).join("copy.json")).unwrap();
            let list = steam_folder(fake).join("config").join("loginusers.vdf");
            fs::copy(&list, list.with_extension("copy")).unwrap();
        }
        Ok(())
    });
    pc.switch_to(COYOTE);
    pc.steam_closes();
    // Back to the moment of the copy: Coyote is in the list, and Grizzly in the registry.
    let app = app_folder(&pc.fake);
    fs::rename(app.join("copy.json"), app.join("switch.json")).unwrap();
    let list = pc.list_file();
    let time = fs::metadata(&list).unwrap().modified().unwrap();
    fs::rename(list.with_extension("copy"), &list).unwrap();
    let file = fs::File::options().write(true).open(&list).unwrap();
    file.set_modified(time).unwrap();
    let grizzly = Value::Text("grizzly".into());
    pc.fake
        .set_value(&root::key(), "AutoLoginUser", &grizzly)
        .unwrap();
    pc.app_starts_again()
}

#[test]
fn an_interrupted_switch_is_undone_without_a_question() {
    let mut pc = cut_off(Pc::new());
    assert!(pc.selected().starts_with("a mix"));
    assert_eq!(pc.run(Task::PutBack), "put back grizzly");
    assert_eq!(pc.selected(), "grizzly");
    assert!(!pc.is_open());
}

#[test]
fn a_steam_that_was_used_since_an_interrupted_switch_leads_to_a_question() {
    let used: [fn(&Pc); 5] = [
        Pc::steam_starts,
        |pc| {
            pc.pass(60);
            write(&pc.fake, &pc.list_file(), &pc.list_text());
        },
        |pc| {
            pc.pass(60);
            save_login(&pc.fake, "grizzly");
        },
        |pc| {
            pc.pass(60);
            let config = steam_folder(&pc.fake).join("config").join("config.vdf");
            write(&pc.fake, &config, "");
        },
        |pc| {
            let other = Value::Text("jellyfish".into());
            pc.fake
                .set_value(&root::key(), "AutoLoginUser", &other)
                .unwrap();
        },
    ];
    for use_steam in used {
        let mut pc = cut_off(Pc::new());
        use_steam(&pc);
        assert_eq!(pc.run(Task::PutBack), "Interrupted, then PutBack");
    }
}

#[test]
fn half_a_login_is_never_taken_for_the_earlier_account() {
    // The app was ended on the way back: the list names Grizzly again, and the registry not yet.
    let mut pc = cut_off(Pc::new());
    let grizzly = users(&[
        row(GRIZZLY, "grizzly", "Grizzly", true, true),
        row(COYOTE, "coyote", "Coyote", true, false),
    ]);
    write(&pc.fake, &pc.list_file(), &grizzly);
    let coyote = Value::Text("coyote".into());
    pc.fake
        .set_value(&root::key(), "AutoLoginUser", &coyote)
        .unwrap();
    pc.steam_starts();
    let mut request = Request::new(Task::PutBack);
    assert_eq!(pc.request(&request), "Interrupted, then PutBack");
    request.answers.agree(Problem::Interrupted);
    assert_eq!(pc.request(&request), "put back grizzly");
    assert_eq!(pc.selected(), "grizzly");
}

// The log, for the script of the final tests

/// Keeps the PC as it is when Steam should start.
struct EndsAtStart(Arc<Fake>, Mutex<Option<(tempfile::TempDir, Fake)>>);

impl Progress for EndsAtStart {
    fn step(&self, step: Step) {
        if step == Step::Starting {
            *lock(&self.1) = Some(copy(&self.0));
        }
    }

    fn cancelled(&self) -> bool {
        false
    }

    fn says_signed_in(&self) -> bool {
        false
    }
}

/// A day with Steam. `installer/test.Tests.ps1` reads the same file, so the script cannot expect
/// other lines than the app writes.
#[test]
fn the_script_of_the_final_tests_reads_these_lines() {
    let mut pc = Pc::new();
    assert_eq!(pc.switch_to(COYOTE), "switched to coyote");
    assert_eq!(pc.switch_to(GRIZZLY), "switched to grizzly");

    pc.cancel_after(20);
    assert_eq!(pc.add(), "Cancelled");
    pc.after(20, |fake| sign_in(fake, JELLYFISH, true));
    assert_eq!(pc.add(), "signed in jellyfish");
    assert_eq!(pc.switch_to(GRIZZLY), "switched to grizzly");
    assert_eq!(pc.remove(JELLYFISH), "nothing");

    let mut plan = lock(&pc.plan);
    plan.ends.insert("coyote", "Sun Jan 31 18:00:03 2027");
    plan.saves.insert("coyote", (4, "Tue Jul 20 18:00:03 2027"));
    drop(plan);
    assert_eq!(pc.renew(&[COYOTE]), "coyote Renewed, done");

    lock(&pc.plan).offline = true;
    assert_eq!(pc.switch_to(COYOTE), "switched to coyote, not confirmed");
    lock(&pc.plan).offline = false;
    assert_eq!(pc.switch_to(GRIZZLY), "switched to grizzly");
    pc.fake.set_screen(Screen::Full, Duration::ZERO);
    assert_eq!(pc.switch_to(COYOTE), "FullScreen");
    pc.fake.set_screen(Screen::Normal, Duration::ZERO);

    // `RASWITCHER_PAUSE` holds the app at this step, and the script ends it there.
    let ended = EndsAtStart(pc.fake.clone(), Mutex::default());
    let _ = pc
        .jobs
        .run(&mut pc.launchers, &switch_with(COYOTE, &[]), &ended);
    let mut pc = Pc::from_copy(lock(&ended.1).take().unwrap());
    assert_eq!(pc.run(Task::PutBack), "put back grizzly");
    let sample = include_str!("../../../installer/test-logs/steam.log");
    log_sample::compare(&app_folder(&pc.fake), "steam.log", sample);
}
