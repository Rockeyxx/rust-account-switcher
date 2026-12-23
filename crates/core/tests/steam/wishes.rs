//! Offline mode and the status that friends see: what the user has wished for, and what has to be
//! there again after the app has come back to an account by itself.

use std::fs;

use raswitcher_core::jobs::Task;
use raswitcher_core::os::fake::Call;

use crate::pc::{COYOTE, GRIZZLY, Pc, app_folder, goes_offline, lock, offline, renewal};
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
        ("coyote Renewed, done", |pc| {
            pc.run(renewal(&[COYOTE], false))
        }),
        ("coyote Renewed, done", |pc| {
            pc.run(renewal(&[COYOTE], true))
        }),
        // Its own login is renewed as well, so Steam opens it online twice.
        ("coyote Renewed, grizzly Renewed, done", |pc| {
            let mut plan = lock(&pc.plan);
            plan.ends.insert("grizzly", "Sun Jan 31 18:00:03 2027");
            plan.saves.insert("grizzly", (4, "Tue Jul 20 18:00:03 2027"));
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
            assert_eq!(offline(&pc.fake, GRIZZLY), marks(without_question), "{result}");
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
