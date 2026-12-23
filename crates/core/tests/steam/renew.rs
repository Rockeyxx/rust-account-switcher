//! Renewing logins: which one gets its turn, what counts as renewed, and that the earlier account
//! always comes back.

use std::fs;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use raswitcher_core::accounts::EndsFrom;
use raswitcher_core::error::Problem;
use raswitcher_core::jobs::{Request, Task};
use raswitcher_core::os::fake::{Call, Fake};
use raswitcher_core::os::{Clock, Registry, Screen, Value};
use raswitcher_core::steam::renew::Outcome;
use raswitcher_core::steam::root;

use crate::left;
use crate::pc::{
    COYOTE, GRIZZLY, JELLYFISH, Pc, app_folder, auto_login, copy, local_vdf, lock, renewal, row,
    save_login, sign_in, users, write,
};

/// 40 days after the start of a test.
const SOON: &str = "Sun Jan 31 18:00:03 2027";
const SOONER: &str = "Sun Jan 10 18:00:03 2027";
/// 210 days after it.
const LONG: &str = "Tue Jul 20 18:00:03 2027";

/// Coyote's login ends in 40 days, and Steam renews it 4 seconds after a logon.
fn renewable() -> Pc {
    let pc = Pc::new();
    let mut plan = lock(&pc.plan);
    plan.ends.insert("coyote", SOON);
    plan.saves.insert("coyote", (4, LONG));
    drop(plan);
    pc
}

/// Jellyfish is saved as well, and its login ends before Coyote's.
fn two_renewable() -> Pc {
    let pc = renewable();
    let rows = [
        row(GRIZZLY, "grizzly", "Grizzly", true, true),
        row(COYOTE, "coyote", "Coyote", true, false),
        row(JELLYFISH, "jellyfish", "Jellyfish", true, false),
    ];
    write(&pc.fake, &pc.list_file(), &users(&rows));
    save_login(&pc.fake, "jellyfish");
    let mut plan = lock(&pc.plan);
    plan.ends.insert("jellyfish", SOONER);
    plan.saves.insert("jellyfish", (4, LONG));
    drop(plan);
    assert_eq!(pc.listed().len(), 3);
    pc
}

fn note_is_there(pc: &Pc) -> bool {
    app_folder(&pc.fake).join("switch.json").exists()
}

/// Whether Steam runs as Grizzly again, and nothing is left of the job.
fn is_back(pc: &Pc) {
    assert_eq!(pc.selected(), "grizzly");
    assert!(pc.is_open());
    assert!(!note_is_there(pc));
}

fn game_runs(fake: &Fake, runs: bool) {
    let game = Value::Dword(if runs { 440 } else { 0 });
    fake.set_value(&root::key(), "RunningAppID", &game).unwrap();
}

fn outcome(pc: &Pc, id: &str) -> Option<(Outcome, bool)> {
    let state = pc.jobs.renewals.read().unwrap();
    state.tries.get(id).map(|last| (last.outcome, last.told))
}

fn rests(pc: &Pc) -> bool {
    pc.jobs.renewals.read().unwrap().stopped_at.is_some()
}

#[test]
fn a_login_is_renewed_and_the_earlier_account_comes_back() {
    let mut pc = renewable();
    let starts = pc.starts();
    let before = pc.fake.now();
    assert_eq!(pc.renew(&[COYOTE]), "coyote Renewed, done");
    is_back(&pc);
    // Twice as Coyote and once as Grizzly, and never with Steam's window.
    let started = pc.fake.started().split_off(starts);
    let quiet: Vec<_> = started.iter().map(|start| start.args.clone()).collect();
    assert_eq!(quiet, vec![vec!["-silent".to_owned()]; 3]);
    assert!(pc.fake.now() - before < Duration::from_secs(60));

    let account = pc.row(COYOTE);
    assert_eq!(left(&pc, COYOTE), Some(210));
    assert_eq!(account.ends_from, Some(EndsFrom::Logged));
    // The user has not used it.
    assert_eq!((account.last_used, account.uses), (None, 0));
    assert_eq!(outcome(&pc, COYOTE), Some((Outcome::Renewed, true)));
    assert!(!rests(&pc));
}

#[test]
fn a_closed_steam_is_closed_again() {
    let mut pc = renewable();
    pc.steam_closes();
    assert_eq!(pc.renew(&[COYOTE]), "coyote Renewed, done");
    assert_eq!(pc.selected(), "grizzly");
    assert!(!pc.is_open() && !note_is_there(&pc));
}

#[test]
fn without_an_earlier_account_steam_stays_closed_with_nobody() {
    let mut pc = renewable();
    pc.fake.delete_value(&root::key(), "AutoLoginUser").unwrap();
    let nobody = pc
        .list_text()
        .replace("\"MostRecent\"\t\t\"1\"", "\"MostRecent\"\t\t\"0\"");
    write(&pc.fake, &pc.list_file(), &nobody);
    assert_eq!(pc.renew(&[COYOTE]), "coyote Renewed, done");
    assert_eq!(auto_login(&pc.fake).unwrap_or_default(), "");
    assert!(!pc.list_text().contains("\"MostRecent\"\t\t\"1\""));
    assert!(!pc.is_open() && !note_is_there(&pc));
}

#[test]
fn the_login_that_ends_first_comes_first() {
    let mut pc = two_renewable();
    lock(&pc.plan).saves.clear();
    pc.switch_to(COYOTE);
    pc.switch_to(JELLYFISH);
    pc.switch_to(GRIZZLY);
    lock(&pc.plan).saves = [("coyote", (4, LONG)), ("jellyfish", (4, LONG))].into();
    let renewed = "jellyfish Renewed, coyote Renewed, done";
    assert_eq!(pc.renew(&[COYOTE, JELLYFISH]), renewed);
    assert_eq!(*lock(&pc.shown.accounts), [JELLYFISH, COYOTE]);
    is_back(&pc);
    // An account that is not in the list is left out, and the signed-in one can be renewed too.
    assert_eq!(pc.renew(&["1", GRIZZLY]), "grizzly NotNeeded, done");
    is_back(&pc);
}

#[test]
fn a_login_that_already_has_60_days_needs_no_second_start() {
    // The PC is 3 hours ahead of UTC, and the logon is some seconds after 09:00.
    for (ends, starts, result) in [
        ("Sat Feb 20 09:30:00 2027", 2, "coyote NotNeeded, done"),
        ("Sat Feb 20 08:30:00 2027", 3, "coyote Renewed, done"),
    ] {
        let mut pc = renewable();
        lock(&pc.plan).ends.insert("coyote", ends);
        let before = pc.starts();
        assert_eq!(pc.renew(&[COYOTE]), result);
        assert_eq!(pc.starts() - before, starts, "{ends}");
        is_back(&pc);
    }
}

#[test]
fn steam_has_60_seconds_to_save_the_login_again() {
    for (after, result) in [
        (58, "coyote Renewed, done"),
        (62, "coyote NotRenewed, done"),
    ] {
        let mut pc = renewable();
        lock(&pc.plan).saves.insert("coyote", (after, LONG));
        assert_eq!(pc.renew(&[COYOTE]), result, "{after}");
        is_back(&pc);
    }
}

#[test]
fn the_new_date_decides() {
    // Steam has saved something, but the login still ends as before.
    let mut pc = renewable();
    lock(&pc.plan).saves.insert("coyote", (4, SOON));
    assert_eq!(pc.renew(&[COYOTE]), "coyote NotRenewed, done");
    assert_eq!(left(&pc, COYOTE), Some(40));
    is_back(&pc);
}

#[test]
fn without_readable_entries_only_the_date_counts() {
    for (ends, result) in [
        (LONG, "coyote Renewed, done"),
        (SOON, "coyote NotRenewed, done"),
    ] {
        let mut pc = renewable();
        write(&pc.fake, &local_vdf(&pc.fake), "\"a\"\n{\n}\n");
        let mut plan = lock(&pc.plan);
        plan.saves.clear();
        drop(plan);
        let plan = pc.plan.clone();
        pc.after(40, move |_| {
            lock(&plan).ends.insert("coyote", ends);
        });
        assert_eq!(pc.renew(&[COYOTE]), result);
        is_back(&pc);
    }
}

#[test]
fn without_a_second_logon_the_app_counts_210_days() {
    let mut pc = renewable();
    let plan = pc.plan.clone();
    // Between the two logons.
    pc.after(14, move |_| lock(&plan).offline = true);
    assert_eq!(pc.renew(&[COYOTE]), "coyote Renewed, done");
    assert_eq!(pc.row(COYOTE).ends_from, Some(EndsFrom::Counted));
    assert_eq!(left(&pc, COYOTE), Some(209));
    is_back(&pc);
}

#[test]
fn a_refused_login_does_not_stop_the_others() {
    let mut pc = two_renewable();
    lock(&pc.plan).refused.insert("jellyfish");
    let result = pc.renew(&[JELLYFISH, COYOTE]);
    assert!(result.contains("jellyfish Refused"), "{result}");
    assert!(result.contains("coyote Renewed"), "{result}");
    assert_eq!(left(&pc, JELLYFISH), None);
    is_back(&pc);

    // The daily check has to tell the user, and the user's own renewal has shown it already.
    assert_eq!(outcome(&pc, JELLYFISH), Some((Outcome::Refused, true)));
    lock(&pc.plan).refused.insert("coyote");
    assert_eq!(pc.run(renewal(&[COYOTE], true)), "coyote Refused, done");
    assert_eq!(outcome(&pc, COYOTE), Some((Outcome::Refused, false)));
    pc.jobs.renewals.told(&[COYOTE.into()]).unwrap();
    assert_eq!(outcome(&pc, COYOTE), Some((Outcome::Refused, true)));
}

#[test]
fn a_login_without_an_entry_does_not_open_steam() {
    let mut pc = Pc::new();
    fs::remove_file(local_vdf(&pc.fake)).unwrap();
    save_login(&pc.fake, "grizzly");
    let starts = pc.starts();
    assert_eq!(pc.renew(&[COYOTE]), "coyote Refused, done");
    assert_eq!(pc.starts(), starts);
    is_back(&pc);
}

#[test]
fn without_a_logon_it_goes_back_and_blames_no_login() {
    let mut pc = two_renewable();
    lock(&pc.plan).offline = true;
    assert_eq!(pc.run(renewal(&[COYOTE, JELLYFISH], true)), "NotConfirmed");
    assert_eq!(pc.selected(), "grizzly");
    assert!(pc.is_open() && !note_is_there(&pc));
    assert_eq!(outcome(&pc, COYOTE), None);
    assert_eq!(outcome(&pc, JELLYFISH), None);
    // Otherwise the daily check would try it again a minute later.
    assert!(rests(&pc));
}

#[test]
fn the_pause_begins_when_a_renewal_was_stopped_and_not_when_it_began() {
    let mut pc = renewable();
    let pause = |pc: &Pc| {
        let state = pc.jobs.renewals.read().unwrap();
        (state.stopped_at, state.stops)
    };
    crate::update_begins(&pc.fake);
    pc.after(50 * 60, crate::update_ends);
    lock(&pc.plan).offline = true;
    for stops in [1, 2] {
        assert_eq!(pc.run(renewal(&[COYOTE], true)), "NotConfirmed");
        let (stopped_at, counted) = pause(&pc);
        assert!(pc.fake.now() - stopped_at.unwrap() < Duration::from_secs(60));
        assert_eq!(counted, stops);
    }
    lock(&pc.plan).offline = false;
    assert_eq!(pc.run(renewal(&[COYOTE], true)), "coyote Renewed, done");
    assert_eq!(pause(&pc), (None, 0));
}

#[test]
fn a_login_can_be_refused_at_the_second_logon() {
    let mut pc = renewable();
    let plan = pc.plan.clone();
    pc.after(14, move |_| {
        lock(&plan).refused.insert("coyote");
    });
    assert_eq!(pc.renew(&[COYOTE]), "coyote Refused, done");
    assert_eq!(left(&pc, COYOTE), None);
    is_back(&pc);
}

#[test]
fn what_was_renewed_before_the_network_went_away_counts() {
    let mut pc = two_renewable();
    let plan = pc.plan.clone();
    // The first account needs about 21 seconds for both logons, and the next one 8 for its first.
    pc.after(25, move |_| lock(&plan).offline = true);
    let result = pc.run(renewal(&[COYOTE, JELLYFISH], true));
    assert!(result.ends_with(" Renewed, NotConfirmed"), "{result}");
    let tried = [COYOTE, JELLYFISH].map(|id| outcome(&pc, id));
    assert_eq!(tried.iter().flatten().count(), 1);
    assert!(rests(&pc));
    assert_eq!(pc.selected(), "grizzly");
}

#[test]
fn a_user_who_comes_back_during_an_update_ends_the_wait() {
    // The update begins after Steam has started as Coyote.
    let mut pc = renewable();
    lock(&pc.plan).offline = true;
    pc.after(3, crate::update_begins);
    pc.cancel_after(600);
    // The way back has to wait for its end too.
    pc.after(700, crate::update_ends);
    let before = pc.fake.now();
    assert_eq!(pc.run(renewal(&[COYOTE], true)), "Cancelled");
    assert!(pc.fake.now() - before >= Duration::from_secs(600));
    assert!(!rests(&pc));
    assert_eq!(outcome(&pc, COYOTE), None);
}

#[test]
fn cancel_counts_after_the_current_account() {
    for automatic in [false, true] {
        let mut pc = two_renewable();
        pc.cancel_after(5);
        let result = pc.run(renewal(&[COYOTE, JELLYFISH], automatic));
        let first = result.strip_suffix(" Renewed, Cancelled");
        assert!(first.is_some_and(|name| !name.contains(' ')), "{result}");
        is_back(&pc);
        // The user has come back, so the daily check can go on as soon as they are away again.
        assert!(!rests(&pc));
    }
}

#[test]
fn what_stops_a_renewal_at_its_start_closes_nothing() {
    type Case = (&'static str, fn(&Pc));
    let cases: [Case; 3] = [
        ("GameRuns", |pc| game_runs(&pc.fake, true)),
        ("FullScreen", |pc| {
            pc.fake.set_screen(Screen::Full, Duration::ZERO);
        }),
        ("RunsAsAdministrator", |pc| {
            pc.runs_instead(|steam| steam.elevated = true);
        }),
    ];
    for (problem, happens) in cases {
        for automatic in [false, true] {
            let mut pc = renewable();
            happens(&pc);
            pc.fake
                .before(Call::Close, |_| panic!("the moment is wrong"));
            let starts = pc.starts();
            assert_eq!(pc.run(renewal(&[COYOTE], automatic)), problem);
            assert_eq!(pc.starts(), starts);
            is_back(&pc);
            assert_eq!(rests(&pc), automatic);
        }
    }
}

#[test]
fn a_game_that_starts_in_between_is_not_closed() {
    // While Steam runs as Coyote for the first and for the second time.
    for seconds in [9, 20] {
        let mut pc = renewable();
        pc.after(seconds, |fake| game_runs(fake, true));
        assert_eq!(pc.renew(&[COYOTE]), "GameRuns, then PutBack");
        assert!(pc.is_open(), "{seconds}");
        assert_eq!(pc.selected(), "coyote");
        assert!(note_is_there(&pc));

        // It still runs when the user wants to go back.
        let mut request = Request::new(Task::PutBack);
        assert_eq!(pc.request(&request), "Interrupted, then PutBack");
        request.answers.agree(Problem::Interrupted);
        assert_eq!(pc.request(&request), "GameRuns, then PutBack");
        assert!(pc.is_open());
        game_runs(&pc.fake, false);
        assert_eq!(pc.request(&request), "put back grizzly");
        is_back(&pc);
    }
}

#[test]
fn an_update_of_steam_is_not_interrupted_by_a_renewal() {
    let mut pc = renewable();
    crate::update_begins(&pc.fake);
    pc.after(300, crate::update_ends);
    let before = pc.fake.now();
    assert_eq!(pc.run(renewal(&[COYOTE], true)), "coyote Renewed, done");
    assert!(pc.fake.now() - before > Duration::from_secs(300));
    is_back(&pc);
}

#[test]
fn an_automatic_renewal_needs_its_file() {
    let mut pc = renewable();
    // A folder with this name cannot be read as a file.
    let file = app_folder(&pc.fake).join("renew.json");
    fs::create_dir_all(&file).unwrap();
    pc.fake.before(Call::Close, |_| panic!("nothing may close"));
    let starts = pc.starts();
    assert_eq!(pc.run(renewal(&[COYOTE], true)), "SwitchFailed");
    assert_eq!(pc.starts(), starts);
    is_back(&pc);

    // The user can still renew.
    let mut pc = renewable();
    fs::create_dir_all(app_folder(&pc.fake).join("renew.json")).unwrap();
    assert_eq!(pc.renew(&[COYOTE]), "coyote Renewed, done");
    is_back(&pc);
}

/// Every kind of call that a renewal makes.
const CALLS: [Call; 4] = [Call::Programs, Call::Close, Call::Start, Call::SetValue];

#[test]
fn a_failure_at_any_step_brings_the_earlier_account_back() {
    for call in CALLS {
        for number in 0.. {
            let mut pc = renewable();
            let reached = Arc::new(Mutex::new(false));
            let (mut count, seen) = (0, reached.clone());
            pc.fake.before(call, move |_| {
                count += 1;
                if count == number + 1 {
                    *lock(&seen) = true;
                    panic!("a crash in this step");
                }
                Ok(())
            });
            let result = pc.renew(&[COYOTE]);
            if !*lock(&reached) {
                assert!(number > 0, "{call:?} is never called");
                break;
            }
            if note_is_there(&pc) {
                assert!(
                    result.ends_with("then PutBack"),
                    "{call:?} {number}: {result}"
                );
                put_back(&mut pc);
            }
            assert_eq!(pc.selected(), "grizzly", "{call:?} {number}: {result}");
            // Many calls of `Programs` only wait for the same thing.
            if call == Call::Programs && number > 60 {
                break;
            }
        }
    }
}

fn put_back(pc: &mut Pc) {
    let mut request = Request::new(Task::PutBack);
    let mut result = pc.request(&request);
    if result == "Interrupted, then PutBack" {
        request.answers.agree(Problem::Interrupted);
        result = pc.request(&request);
    }
    assert_eq!(result, "put back grizzly");
}

#[test]
fn an_app_that_is_ended_at_any_moment_puts_the_account_back_at_its_next_start() {
    let mut pc = two_renewable();
    let copies = Arc::new(Mutex::new(Vec::new()));
    for call in CALLS {
        let copies = copies.clone();
        pc.fake.before(call, move |fake| {
            lock(&copies).push((call, copy(fake)));
            Ok(())
        });
    }
    let result = pc.renew(&[COYOTE, JELLYFISH]);
    assert!(result.ends_with("Renewed, done"), "{result}");
    let copies = std::mem::take(&mut *lock(&copies));
    assert!(copies.len() > 30);
    let mut repaired = 0;
    for (number, (call, copy)) in copies.into_iter().enumerate() {
        let mut pc = Pc::from_copy(copy);
        if note_is_there(&pc) {
            put_back(&mut pc);
            repaired += 1;
        }
        assert_eq!(pc.selected(), "grizzly", "{call:?} {number}");
        assert!(!note_is_there(&pc));
    }
    assert!(repaired > 20, "{repaired}");
}

#[test]
fn a_new_sign_in_is_not_a_renewal() {
    // Coyote was never opened, so its date is unknown. Then the user signs in with a password.
    let mut pc = Pc::new();
    assert_eq!(pc.row(COYOTE).ends, None);
    sign_in(&pc.fake, COYOTE, true);
    pc.pass(5);
    assert_eq!(left(&pc, COYOTE), Some(209));
    // Steam logs the date at the first logon now, and nothing is left to do.
    lock(&pc.plan).ends.insert("coyote", LONG);
    assert_eq!(pc.renew(&[COYOTE]), "coyote NotNeeded, done");
    assert_eq!(pc.row(COYOTE).ends_from, Some(EndsFrom::Logged));
}
