//! Offline mode and the status that friends see: what the user has wished for, and what has to be
//! there again after the app has come back to an account by itself.

use std::fs;
use std::time::Duration;

use raswitcher_core::error::Problem;
use raswitcher_core::jobs::{Request, Task};
use raswitcher_core::launcher::{Status, Wish};
use raswitcher_core::os::Clock;
use raswitcher_core::os::fake::{Call, Running};

use crate::pc::{
    COYOTE, GRIZZLY, JELLYFISH, Pc, app_folder, goes_offline, local_config, lock, offline, renewal,
    sign_in, steam_folder, write,
};
use crate::{LOCKED, cut_off};

// Offline mode comes back

/// Grizzly is signed in, and the user has set it to offline mode in Steam.
fn grizzly_is_offline(without_question: bool) -> Pc {
    let pc = Pc::new();
    goes_offline(&pc.fake, GRIZZLY, without_question);
    pc
}

fn marks(without_question: bool) -> (String, String) {
    ("1".into(), u8::from(without_question).to_string())
}

/// Each way in which the app comes back to the earlier account by itself.
#[test]
fn an_account_in_offline_mode_is_in_it_again_after_the_app_has_come_back() {
    type Case = (&'static str, fn(&mut Pc) -> String);
    let cases: [Case; 7] = [
        ("coyote NotNeeded, done", |pc| {
            pc.run(renewal(&[COYOTE], false))
        }),
        ("coyote NotNeeded, done", |pc| {
            pc.run(renewal(&[COYOTE], true))
        }),
        // Its own login is renewed as well, so Steam opens it online twice.
        ("coyote NotNeeded, grizzly Renewed, done", |pc| {
            let mut plan = lock(&pc.plan);
            plan.ends.insert("grizzly", "Sun Jan 31 18:00:03 2027");
            plan.saves
                .insert("grizzly", (4, "Tue Jul 20 18:00:03 2027"));
            drop(plan);
            pc.run(renewal(&[GRIZZLY, COYOTE], true))
        }),
        ("SwitchFailed", |pc| {
            pc.fake.fail(Call::SetValue, 1, LOCKED);
            pc.switch_to(COYOTE)
        }),
        ("Cancelled", |pc| {
            lock(&pc.plan).refused.insert("coyote");
            pc.cancel_after(60);
            pc.switch_to(COYOTE)
        }),
        ("Cancelled", |pc| {
            pc.cancel_after(60);
            pc.add()
        }),
        // The user signs in to the same account again, and gives up.
        ("Cancelled", |pc| {
            pc.cancel_after(60);
            pc.run(Task::SignIn {
                launcher: "Steam".into(),
                account: GRIZZLY.into(),
            })
        }),
    ];
    for (result, job) in cases {
        for without_question in [true, false] {
            let mut pc = grizzly_is_offline(without_question);
            assert_eq!(job(&mut pc), result);
            assert_eq!(pc.selected(), "grizzly", "{result}");
            assert_eq!(
                offline(&pc.fake, GRIZZLY),
                marks(without_question),
                "{result}"
            );
        }
    }
}

#[test]
fn offline_mode_comes_back_after_an_interrupted_switch() {
    let mut pc = cut_off(grizzly_is_offline(false));
    assert_eq!(pc.run(Task::PutBack), "put back grizzly");
    assert_eq!(offline(&pc.fake, GRIZZLY), marks(false));

    // The version before did not write it into the note. Then Steam's own list counts.
    let mut pc = cut_off(grizzly_is_offline(true));
    let note = app_folder(&pc.fake).join("switch.json");
    let mut old: serde_json::Value = serde_json::from_slice(&fs::read(&note).unwrap()).unwrap();
    assert!(old.as_object_mut().unwrap().remove("offline").is_some());
    fs::write(&note, old.to_string()).unwrap();
    assert_eq!(pc.run(Task::PutBack), "put back grizzly");
    assert_eq!(offline(&pc.fake, GRIZZLY), marks(true));
}

#[test]
fn a_normal_switch_signs_in_online() {
    let mut pc = grizzly_is_offline(true);
    assert_eq!(pc.switch_to(COYOTE), "switched to coyote");
    // Only the logon proves that the login works.
    assert_eq!(pc.switch_to(GRIZZLY), "switched to grizzly");
    assert_eq!(offline(&pc.fake, GRIZZLY), ("0".into(), "0".into()));
}

// Wishes

fn wish(wish: Wish) -> Request {
    Request::new(Task::Switch {
        launcher: "Steam".into(),
        account: COYOTE.into(),
        wish: Some(wish),
    })
}

const SETTINGS: &str = "\"UserLocalConfigStore\"\n{\n}\n";

fn with_settings() -> Pc {
    let pc = Pc::new();
    write(&pc.fake, &local_config(&pc.fake, COYOTE), SETTINGS);
    lock(&pc.plan).seen.clear();
    pc
}

fn seen(pc: &Pc) -> Vec<(String, String)> {
    lock(&pc.plan).seen.clone()
}

fn pair(one: &str, other: &str) -> (String, String) {
    (one.into(), other.into())
}

#[test]
fn friends_see_the_status_from_the_first_logon_on() {
    let mut pc = with_settings();
    for (status, number) in [
        (Status::Invisible, "7"),
        (Status::Away, "3"),
        (Status::Online, "1"),
        (Status::Invisible, "7"),
    ] {
        lock(&pc.plan).seen.clear();
        assert_eq!(
            pc.request(&wish(Wish::Appear(status))),
            "switched to coyote"
        );
        assert_eq!(seen(&pc), [pair("coyote", number)]);
    }
    // Steam keeps it for the next normal switch.
    pc.switch_to(GRIZZLY);
    pc.switch_to(COYOTE);
    assert_eq!(seen(&pc).pop(), Some(pair("coyote", "7")));
    assert_eq!(offline(&pc.fake, COYOTE).0, "0");
}

#[test]
fn a_status_that_cannot_be_set_leads_to_a_question() {
    let mut request = wish(Wish::Appear(Status::Invisible));
    for settings in [None, Some("\"UserLocalConfigStore\" {")] {
        let mut pc = Pc::new();
        if let Some(settings) = settings {
            write(&pc.fake, &local_config(&pc.fake, COYOTE), settings);
        }
        let (list, starts) = (pc.list_text(), pc.starts());
        request.answers = Default::default();
        assert_eq!(pc.request(&request), "StatusNotSet");
        assert_eq!((pc.list_text(), pc.starts()), (list, starts));
        assert!(pc.is_open());

        request.answers.agree(Problem::StatusNotSet);
        assert_eq!(pc.request(&request), "switched to coyote");
    }

    // The file breaks after the check, while Steam closes.
    let mut pc = with_settings();
    pc.fake.before(Call::Close, |fake| {
        write(fake, &local_config(fake, COYOTE), "\"");
        Ok(())
    });
    request.answers = Default::default();
    assert_eq!(pc.request(&request), "StatusNotSet");
    assert_eq!(pc.selected(), "grizzly");
    pc.pass(60);
    assert!(seen(&pc).iter().all(|(who, _)| who == "grizzly"));
}

#[test]
fn a_switch_in_offline_mode_does_not_wait_for_a_logon() {
    let mut pc = with_settings();
    let begin = pc.fake.now();
    let request = wish(Wish::OfflineMode);
    assert_eq!(pc.request(&request), "switched to coyote, not confirmed");
    assert!(pc.fake.now() - begin < Duration::from_secs(30));
    assert_eq!(offline(&pc.fake, COYOTE), marks(true));
    assert!(seen(&pc).is_empty() && pc.is_open());
    assert_eq!(pc.selected(), "coyote");
    let settings = local_config(&pc.fake, COYOTE);
    assert_eq!(pc.read(&settings), SETTINGS);

    // Steam is started again if it vanishes.
    let mut pc = with_settings();
    lock(&pc.plan).vanishes = 1;
    assert_eq!(pc.request(&request), "switched to coyote, not confirmed");
    assert!(pc.is_open());
}

/// On 2026-12-23 this took 17 seconds on the owner's PC, and 15 of them came after Steam was ready.
#[test]
fn a_switch_in_offline_mode_ends_when_steam_has_its_window() {
    let mut pc = with_settings();
    pc.fake.on_start("steam.exe", |fake| {
        let helper = steam_folder(fake).join("bin/cef/cef.win64/steamwebhelper.exe");
        fake.after(Duration::from_secs(2), |fake| {
            fake.run(Running::new(helper));
        });
        Ok(())
    });
    let begin = pc.fake.now();
    let request = wish(Wish::OfflineMode);
    assert_eq!(pc.request(&request), "switched to coyote, not confirmed");
    assert!(pc.fake.now() - begin < Duration::from_secs(4));
    assert!(pc.is_open());
}

#[test]
fn an_ended_login_is_named_before_a_switch_in_offline_mode() {
    let mut pc = Pc::new();
    lock(&pc.plan)
        .ends
        .insert("coyote", "Wed Feb  3 18:00:03 2027");
    pc.switch_to(COYOTE);
    pc.switch_to(GRIZZLY);
    pc.rows();
    pc.pass(400 * 24 * 3600);
    let list = pc.list_text();
    assert_eq!(pc.request(&wish(Wish::OfflineMode)), "LoginUnusable");
    assert_eq!(pc.list_text(), list);
}

#[test]
fn a_game_starts_only_with_the_confirmed_account() {
    let games = |pc: &Pc| lock(&pc.plan).games.clone();
    let game = wish(Wish::Game(440));
    let mut pc = Pc::new();
    assert_eq!(pc.request(&game), "switched to coyote, with a game");
    assert_eq!(games(&pc), [pair("440", "coyote")]);
    let logs = app_folder(&pc.fake).join("Logs");
    let logs = fs::read_dir(logs).unwrap();
    let log: String = logs.map(|f| pc.read(&f.unwrap().path())).collect();
    assert!(log.contains("440") && !log.contains(COYOTE), "{log}");

    let mut pc = Pc::new();
    lock(&pc.plan).offline = true;
    assert_eq!(pc.request(&game), "switched to coyote, not confirmed");
    assert_eq!(games(&pc), []);

    // The switch has worked, also if the game cannot be started.
    let mut pc = Pc::new();
    let mut steam_started = false;
    pc.fake.before(Call::Start, move |_| {
        match std::mem::replace(&mut steam_started, true) {
            true => Err(Problem::DidNotStart.into()),
            false => Ok(()),
        }
    });
    assert_eq!(pc.request(&game), "switched to coyote");
    assert_eq!((games(&pc), pc.selected()), (vec![], "coyote".into()));

    // Steam refuses the login, and the user signs in to another account.
    let mut pc = Pc::new();
    lock(&pc.plan).refused.insert("coyote");
    pc.after(40, |fake| sign_in(fake, JELLYFISH, true));
    assert_eq!(pc.request(&game), "signed in jellyfish, instead of coyote");
    assert_eq!(games(&pc), []);
}

#[test]
fn a_wish_survives_a_copy_of_the_app_with_more_rights() {
    for kind in [
        Wish::Appear(Status::Invisible),
        Wish::OfflineMode,
        Wish::Game(440),
    ] {
        let request = wish(kind);
        let text = serde_json::to_string(&request).unwrap();
        assert_eq!(serde_json::from_str::<Request>(&text).unwrap(), request);
    }
}
