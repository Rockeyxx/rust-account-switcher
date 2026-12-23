//! Only one copy of the app runs for each Windows user. A new one hands its request over and ends.

use std::time::Duration;

use raswitcher_core::{
    error::Result,
    os::{Clock, wait_until},
};

use crate::start::Message;

/// The place that only one copy can hold, and the way to the copy that holds it.
pub trait Copies {
    /// Gives the place back when it is dropped.
    type Place;

    /// Nothing means that another copy has it.
    fn take(&self) -> Result<Option<Self::Place>>;

    /// Fails if no copy has taken the message.
    fn tell(&self, message: &Message) -> Result<()>;

    /// Waits until the copy with this process ID has ended. Says whether that happened in time.
    fn wait_for_end(&self, process: u32, at_most: Duration) -> Result<bool>;
}

/// How long a new copy tries to reach the running one.
const REACH: Duration = Duration::from_secs(10);
/// A switch that is not waiting for the user is over by then.
const END: Duration = Duration::from_secs(3 * 60);

#[derive(Debug, PartialEq, Eq)]
pub enum Taken<P> {
    /// No other copy runs.
    Place(P),
    /// The running copy has the message, or there was nothing to tell it.
    PassedOn,
    /// Another copy seems to run, but it does not answer.
    NoAnswer,
}

/// Takes the place, or tells the running copy what to do.
pub fn take_or_tell<C: Copies>(
    copies: &C,
    clock: &(impl Clock + ?Sized),
    message: Option<&Message>,
) -> Taken<C::Place> {
    let mut taken = Taken::NoAnswer;
    // The running copy can end between the two questions, and then the place is free.
    let _ = wait_until(clock, REACH, || {
        match copies.take() {
            Ok(Some(place)) => taken = Taken::Place(place),
            Ok(None) if message.is_none_or(|message| copies.tell(message).is_ok()) => {
                taken = Taken::PassedOn;
            }
            _ => return Ok(false),
        }
        Ok(true)
    });
    taken
}

/// Asks the running copy to end and waits for it. It finishes its job first. The place that comes
/// back keeps new copies away.
pub fn end_others<C: Copies>(copies: &C, clock: &(impl Clock + ?Sized)) -> Option<C::Place> {
    let mut place = None;
    let _ = wait_until(clock, END, || {
        // Somebody can open the window again in the meantime, so it is asked each time.
        place = copies.take().ok().flatten();
        if place.is_none() {
            let _ = copies.tell(&Message::Quit);
        }
        Ok(place.is_some())
    });
    place
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use raswitcher_core::{error::Error, os::fake::Fake};

    use super::*;

    /// The running copy ends after some questions.
    #[derive(Default)]
    struct Running {
        questions_left: Cell<Option<u32>>,
        answers: bool,
        heard: RefCell<Vec<Message>>,
    }

    impl Copies for Running {
        type Place = ();

        fn take(&self) -> Result<Option<()>> {
            let left = self.questions_left.get();
            self.questions_left.set(left.map(|n| n.saturating_sub(1)));
            Ok((left == Some(0)).then_some(()))
        }

        fn tell(&self, message: &Message) -> Result<()> {
            if !self.answers {
                return Err(Error::unexpected("no answer"));
            }
            self.heard.borrow_mut().push(message.clone());
            Ok(())
        }

        fn wait_for_end(&self, _: u32, _: Duration) -> Result<bool> {
            unreachable!()
        }
    }

    fn running(answers: bool) -> Running {
        Running {
            answers,
            ..Running::default()
        }
    }

    #[test]
    fn the_first_copy_gets_the_place() {
        let copies = running(false);
        copies.questions_left.set(Some(0));
        let clock = Fake::new("/unused");
        let taken = take_or_tell(&copies, &clock, Some(&Message::Show));
        assert_eq!(taken, Taken::Place(()));
    }

    #[test]
    fn the_second_copy_passes_its_message_on_once() {
        let copies = running(true);
        let clock = Fake::new("/unused");
        let taken = take_or_tell(&copies, &clock, Some(&Message::Show));
        assert_eq!(taken, Taken::PassedOn);
        assert_eq!(*copies.heard.borrow(), [Message::Show]);
    }

    #[test]
    fn a_second_icon_ends_without_a_word() {
        let copies = running(true);
        let taken = take_or_tell(&copies, &Fake::new("/unused"), None);
        assert_eq!(taken, Taken::PassedOn);
        assert!(copies.heard.borrow().is_empty());
    }

    #[test]
    fn a_copy_that_ends_in_the_meantime_leaves_the_place() {
        let copies = running(false);
        copies.questions_left.set(Some(3));
        let taken = take_or_tell(&copies, &Fake::new("/unused"), Some(&Message::Show));
        assert_eq!(taken, Taken::Place(()));
    }

    #[test]
    fn a_silent_copy_is_given_up_after_ten_seconds() {
        let clock = Fake::new("/unused");
        let before = clock.now();
        let taken = take_or_tell(&running(false), &clock, Some(&Message::Show));
        assert_eq!(taken, Taken::NoAnswer);
        assert_eq!(clock.now() - before, REACH);
    }

    #[test]
    fn the_installer_waits_until_the_last_copy_has_ended() {
        let copies = running(true);
        copies.questions_left.set(Some(20));
        let clock = Fake::new("/unused");
        assert!(end_others(&copies, &clock).is_some());
        assert!(!copies.heard.borrow().is_empty());
        assert!(copies.heard.borrow().iter().all(|m| *m == Message::Quit));

        let before = clock.now();
        assert!(end_others(&running(true), &clock).is_none());
        assert_eq!(clock.now() - before, END);
    }
}
