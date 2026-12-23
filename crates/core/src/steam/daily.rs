//! The rules of the daily check. The app asks [`next`] once a minute what to do now. This file only
//! decides. It never looks at the PC itself.

use time::{Date, Duration, OffsetDateTime};

use crate::accounts::Account;
use crate::dates::days_left;
use crate::settings::{Renew, Settings};
use crate::steam::end_dates::RENEWED_BEFORE_END;
use crate::steam::renew::{Outcome, State, Try};

/// The next day's start goes on.
const GIVES_UP_AFTER: Duration = Duration::hours(23);
/// After a try that brought no new date.
const LEFT_ALONE: Duration = Duration::days(7);
/// After an automatic renewal that Steam, the network or a crash has stopped. Without it, Steam
/// would open and close every minute, the whole night. The pause doubles each time, up to
/// [`LEFT_ALONE`], because the reason can be one that stays.
const PAUSE: Duration = Duration::hours(4);

/// All that the check knows at one moment.
pub struct Moment<'a> {
    pub now: OffsetDateTime,
    /// When Windows has started this check, and which day that was here.
    pub began: OffsetDateTime,
    pub day: Date,
    pub settings: &'a Settings,
    /// The saved Steam accounts, after `refresh`.
    pub accounts: &'a [Account],
    pub state: &'a State,
    /// Whether there is a note of an interrupted job.
    pub interrupted: bool,
    /// From [`user_is_away`](crate::games::user_is_away): the screen is locked or there was no input
    /// for 5 minutes, and no game runs.
    pub away: bool,
    pub online: bool,
}

/// What to do now. The accounts are named by their IDs, and the login that ends first comes first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// The daily task is not needed any more. The check ends.
    RemoveTask,
    /// Repair an interrupted job. If this needs a question, the check ends without `checked`.
    PutBack,
    /// Show one notification for these logins, with the button Renew.
    Notify(Vec<String>),
    /// Say that these accounts need a new sign-in.
    AskForSignIn(Vec<String>),
    /// Renew these logins without any question.
    Renew(Vec<String>),
    /// Ask again in a minute.
    Wait,
    /// The check of this day is done.
    End,
}

pub fn next(moment: &Moment<'_>) -> Action {
    let settings = moment.settings;
    let state = moment.state;
    let mut accounts: Vec<_> = moment.accounts.iter().collect();
    accounts.retain(|account| account.removed_at.is_none());
    // An unknown date is `None` and comes first, because this login can end at any time.
    accounts.sort_by_key(|account| account.ends);
    let ids_of = |fits: &dyn Fn(&Account) -> bool| -> Vec<String> {
        let accounts = accounts.iter().filter(|account| fits(account));
        accounts.map(|account| account.id.clone()).collect()
    };

    let automatic = settings.renew == Renew::Away;
    if accounts.is_empty() || !(settings.warn || automatic) {
        return Action::RemoveTask;
    }
    if moment.interrupted {
        return Action::PutBack;
    }
    if state.last_check == Some(moment.day) {
        return Action::End;
    }
    let refused = ids_of(&|account| {
        let last = state.tries.get(&account.id);
        last.is_some_and(|last| last.outcome == Outcome::Refused && !last.told)
            && has_ended(account, moment.now)
    });
    if !refused.is_empty() {
        return Action::AskForSignIn(refused);
    }
    let due = ids_of(&|account| is_due(account, settings.warn_days, moment.now));
    if !due.is_empty() && state.last_notified != Some(moment.day) {
        return Action::Notify(due);
    }
    if !automatic || gives_up(moment.began, moment.now) {
        return Action::End;
    }
    let left = ids_of(&|account| {
        let last = state.tries.get(&account.id);
        can_be_renewed(account, moment.now) && !last.is_some_and(|last| rests(last, moment.now))
    });
    if left.is_empty() {
        return Action::End;
    }
    let pause = (PAUSE * 2_i32.pow(state.stops.clamp(1, 7) - 1)).min(LEFT_ALONE);
    let pauses = state
        .stopped_at
        .is_some_and(|at| is_near(at, moment.now, pause));
    if moment.away && moment.online && !pauses {
        Action::Renew(left)
    } else {
        Action::Wait
    }
}

/// Fewer than 60 days left or an unknown date, and not ended. Before that, Steam does not renew it.
pub fn can_be_renewed(account: &Account, now: OffsetDateTime) -> bool {
    let is_near_its_end = |ends| ends - now < RENEWED_BEFORE_END;
    !has_ended(account, now) && account.ends.is_none_or(is_near_its_end)
}

/// Whether a check that began then has waited long enough. A renewal of it stops then as well.
pub fn gives_up(began: OffsetDateTime, now: OffsetDateTime) -> bool {
    !is_near(began, now, GIVES_UP_AFTER)
}

/// Can be renewed, and has reached the warning setting or has an unknown date.
pub fn is_due(account: &Account, warn_days: u32, now: OffsetDateTime) -> bool {
    let left = account.ends.and_then(|ends| days_left(ends, now));
    can_be_renewed(account, now) && left.is_none_or(|left| left <= warn_days)
}

pub(super) fn has_ended(account: &Account, now: OffsetDateTime) -> bool {
    account.ends.is_some_and(|ends| ends <= now)
}

fn rests(last: &Try, now: OffsetDateTime) -> bool {
    is_near(last.at, now, LEFT_ALONE)
}

/// Whether the two times are less than this apart. The clock of the PC can have been moved in both
/// directions, and the check must not wait for years then.
fn is_near(one: OffsetDateTime, other: OffsetDateTime, limit: Duration) -> bool {
    (one - other).abs() < limit
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use time::macros::{date, datetime};

    use super::*;

    const NOW: OffsetDateTime = datetime!(2026-12-22 09:00 UTC);
    const DAY: Date = date!(2026 - 12 - 22);

    fn away() -> Settings {
        Settings {
            renew: Renew::Away,
            ..Settings::default()
        }
    }

    fn with_warning(warn: bool, warn_days: u32, renew: Renew) -> Settings {
        Settings {
            warn,
            warn_days,
            renew,
            ..Settings::default()
        }
    }

    /// An account whose login ends after this time.
    fn login(id: &str, left: Duration) -> Account {
        Account {
            id: id.into(),
            ends: Some(NOW + left),
            ..Account::default()
        }
    }

    fn without_date(id: &str) -> Account {
        Account {
            id: id.into(),
            ..Account::default()
        }
    }

    fn tried(id: &str, at: OffsetDateTime, outcome: Outcome) -> State {
        let last = Try {
            at,
            outcome,
            told: false,
        };
        State {
            tries: BTreeMap::from([(id.into(), last)]),
            ..State::default()
        }
    }

    fn notified() -> State {
        State {
            last_notified: Some(DAY),
            ..State::default()
        }
    }

    /// A quiet moment: the user is away, and nothing was done today.
    fn moment<'a>(settings: &'a Settings, accounts: &'a [Account], state: &'a State) -> Moment<'a> {
        Moment {
            now: NOW,
            began: NOW,
            day: DAY,
            settings,
            accounts,
            state,
            interrupted: false,
            away: true,
            online: true,
        }
    }

    fn ids(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|&id| id.into()).collect()
    }

    // Rule 1

    #[test]
    fn the_task_goes_when_nothing_needs_it() {
        let accounts = [login("a", Duration::days(1))];
        let mut removed = login("b", Duration::days(1));
        removed.removed_at = Some(NOW);
        let removed = [removed];
        let cases: [(bool, Renew, &[Account], bool); 6] = [
            (false, Renew::Off, &accounts, true),
            (true, Renew::Off, &accounts, false),
            (false, Renew::Away, &accounts, false),
            (true, Renew::Away, &accounts, false),
            (true, Renew::Away, &[], true),
            (true, Renew::Away, &removed, true),
        ];
        for (warn, renew, accounts, goes) in cases {
            let settings = with_warning(warn, 20, renew);
            let action = next(&moment(&settings, accounts, &State::default()));
            assert_eq!(action == Action::RemoveTask, goes, "{warn} {renew:?}");
        }
    }

    // Rule 2

    #[test]
    fn an_interrupted_job_comes_first() {
        let accounts = [login("a", Duration::days(1))];
        for settings in [with_warning(true, 20, Renew::Off), away()] {
            let state = State {
                last_check: Some(DAY),
                ..State::default()
            };
            let moment = Moment {
                interrupted: true,
                ..moment(&settings, &accounts, &state)
            };
            assert_eq!(next(&moment), Action::PutBack);
        }
    }

    // Rule 3

    #[test]
    fn a_check_that_is_done_is_not_done_again_on_that_day() {
        let accounts = [login("a", Duration::days(1))];
        let days = [
            (DAY, Action::End),
            (date!(2026 - 12 - 21), Action::Notify(ids(&["a"]))),
            // The clock was wrong, and is right again.
            (date!(2029 - 01 - 01), Action::Notify(ids(&["a"]))),
        ];
        for (last_check, action) in days {
            let state = State {
                last_check: Some(last_check),
                ..State::default()
            };
            let settings = away();
            assert_eq!(next(&moment(&settings, &accounts, &state)), action);
        }
    }

    // Rule 4

    #[test]
    fn a_login_is_due_from_the_warning_day_on() {
        let (day, second) = (Duration::DAY, Duration::SECOND);
        for (warn_days, left, due) in [
            (20, day * 21, false),
            (20, day * 21 - second, true),
            (20, day * 20, true),
            (20, second, true),
            (20, Duration::ZERO, false),
            (20, -day, false),
            (5, day * 6, false),
            (5, day * 6 - second, true),
            // Steam cannot renew it before that.
            (60, day * 60, false),
            (60, day * 60 - second, true),
        ] {
            let settings = with_warning(true, warn_days, Renew::Off);
            let accounts = [login("a", left)];
            let action = next(&moment(&settings, &accounts, &State::default()));
            let expected = if due {
                Action::Notify(ids(&["a"]))
            } else {
                Action::End
            };
            assert_eq!(action, expected, "{left} of {warn_days}");
        }
    }

    #[test]
    fn one_notification_a_day_names_all_due_logins() {
        let settings = with_warning(true, 20, Renew::Off);
        let accounts = [
            login("later", Duration::days(15)),
            login("not due", Duration::days(40)),
            without_date("unknown"),
            login("ended", Duration::ZERO),
            login("first", Duration::days(3)),
        ];
        let due = ids(&["unknown", "first", "later"]);
        assert_eq!(
            next(&moment(&settings, &accounts, &State::default())),
            Action::Notify(due.clone())
        );
        assert_eq!(
            next(&moment(&settings, &accounts, &notified())),
            Action::End
        );

        // Nobody has pressed anything, so it comes back the next day.
        let state = notified();
        let tomorrow = Moment {
            now: NOW + Duration::DAY,
            began: NOW + Duration::DAY,
            day: DAY.next_day().unwrap(),
            ..moment(&settings, &accounts, &state)
        };
        assert_eq!(next(&tomorrow), Action::Notify(due));
    }

    // Rule 5

    #[test]
    fn every_login_that_steam_can_renew_gets_its_turn() {
        let settings = away();
        let accounts = [
            login("59 days", Duration::days(60) - Duration::SECOND),
            login("60 days", Duration::days(60)),
            login("ended", Duration::ZERO),
            login("30 days", Duration::days(30)),
        ];
        let action = next(&moment(&settings, &accounts, &State::default()));
        assert_eq!(action, Action::Renew(ids(&["30 days", "59 days"])));

        let accounts = [without_date("b"), login("a", Duration::days(1))];
        let action = next(&moment(&settings, &accounts, &notified()));
        assert_eq!(action, Action::Renew(ids(&["b", "a"])));
    }

    #[test]
    fn it_waits_until_the_user_is_away_and_the_pc_is_online() {
        let settings = away();
        let accounts = [login("a", Duration::days(30))];
        for (away, online) in [(false, true), (true, false), (false, false)] {
            let state = State::default();
            let moment = Moment {
                away,
                online,
                ..moment(&settings, &accounts, &state)
            };
            assert_eq!(next(&moment), Action::Wait, "{away} {online}");
        }
    }

    #[test]
    fn a_try_without_a_new_date_is_not_repeated_for_7_days() {
        let settings = away();
        let week = Duration::days(7);
        for (ago, action) in [
            (Duration::ZERO, Action::End),
            (week - Duration::SECOND, Action::End),
            (week, Action::Renew(ids(&["a"]))),
            // The clock was set back after the try.
            (-Duration::DAY, Action::End),
            (-week, Action::Renew(ids(&["a"]))),
            (-Duration::days(900), Action::Renew(ids(&["a"]))),
        ] {
            let accounts = [login("a", Duration::days(30))];
            let state = tried("a", NOW - ago, Outcome::NotRenewed);
            let action_now = next(&moment(&settings, &accounts, &state));
            assert_eq!(action_now, action, "{ago}");

            // Another login does not have to wait for it.
            let accounts = [accounts[0].clone(), login("b", Duration::days(40))];
            let Action::Renew(logins) = next(&moment(&settings, &accounts, &state)) else {
                panic!("b can be renewed");
            };
            assert_eq!(logins.last().unwrap(), "b");
            assert_eq!(logins.len(), usize::from(action != Action::End) + 1);
        }
    }

    #[test]
    fn a_renewal_that_was_stopped_is_not_repeated_at_once() {
        let settings = away();
        let accounts = [login("a", Duration::days(30))];
        // After the first, second, sixth, seventh and every later one.
        for (stops, hours) in [
            (1, 4),
            (2, 8),
            (6, 128),
            (7, 168),
            (8, 168),
            (u32::MAX, 168),
        ] {
            let pause = Duration::hours(hours);
            for (ago, action) in [
                (Duration::ZERO, Action::Wait),
                (pause - Duration::SECOND, Action::Wait),
                (pause, Action::Renew(ids(&["a"]))),
                (-Duration::HOUR, Action::Wait),
                (-pause, Action::Renew(ids(&["a"]))),
            ] {
                let state = State {
                    stopped_at: Some(NOW - ago),
                    stops,
                    ..State::default()
                };
                let action_now = next(&moment(&settings, &accounts, &state));
                assert_eq!(action_now, action, "{ago} after {stops}");
            }
        }
    }

    // Rule 6

    #[test]
    fn a_due_login_is_named_although_the_app_renews_by_itself() {
        let accounts = [
            login("a", Duration::days(20)),
            login("b", Duration::days(21)),
        ];
        for warn in [true, false] {
            let settings = with_warning(warn, 20, Renew::Away);
            let first = next(&moment(&settings, &accounts, &State::default()));
            assert_eq!(first, Action::Notify(ids(&["a"])));
            let then = next(&moment(&settings, &accounts, &notified()));
            assert_eq!(then, Action::Renew(ids(&["a", "b"])));
        }
        // It is named again every day, also while the app leaves it alone.
        let state = tried("a", NOW, Outcome::NotRenewed);
        let settings = away();
        let action = next(&moment(&settings, &accounts[..1], &state));
        assert_eq!(action, Action::Notify(ids(&["a"])));
    }

    // Rule 7

    #[test]
    fn a_refused_login_is_told_once() {
        let settings = away();
        let mut state = tried("a", NOW, Outcome::Refused);
        let accounts = [login("a", Duration::ZERO)];
        let action = next(&moment(&settings, &accounts, &state));
        assert_eq!(action, Action::AskForSignIn(ids(&["a"])));

        // The user has signed in again before the notification.
        let new = [login("a", Duration::days(200))];
        assert_eq!(next(&moment(&settings, &new, &state)), Action::End);

        state.tries.get_mut("a").unwrap().told = true;
        assert_eq!(next(&moment(&settings, &accounts, &state)), Action::End);
        let state = tried("a", NOW, Outcome::NotRenewed);
        assert_eq!(next(&moment(&settings, &accounts, &state)), Action::End);
    }

    // Rule 8

    #[test]
    fn it_gives_up_after_23_hours() {
        let settings = away();
        let accounts = [login("a", Duration::days(30))];
        let hours = Duration::hours(23);
        for (since, action) in [
            (hours - Duration::SECOND, Action::Wait),
            (hours, Action::End),
            (Duration::days(400), Action::End),
            // The clock was set back.
            (-Duration::HOUR, Action::Wait),
            (-Duration::days(400), Action::End),
        ] {
            let state = State::default();
            let moment = Moment {
                began: NOW - since,
                away: false,
                ..moment(&settings, &accounts, &state)
            };
            assert_eq!(next(&moment), action, "{since}");
        }
    }

    #[test]
    fn a_check_that_goes_on_after_midnight_does_not_notify_again() {
        let settings = away();
        let accounts = [login("a", Duration::days(10))];
        let state = notified();
        // `day` stays the day of the start.
        let moment = Moment {
            now: NOW + Duration::hours(20),
            away: false,
            ..moment(&settings, &accounts, &state)
        };
        assert_eq!(next(&moment), Action::Wait);
    }
}
