//! The start options as data, and what a new copy passes on to the running one.

/// Protocol link that opens the window.
pub const OPEN_LINK: &str = "raswitcher:open";
/// Prefix of the protocol link opened by the Renew button of a notification.
pub const RENEW_LINK_PREFIX: &str = "raswitcher:renew?code=";

/// The code of a notification. The app makes it up, so it is never longer.
const LONGEST_CODE: usize = 64;

/// Accepts only non-empty ASCII alphanumeric renewal codes up to `LONGEST_CODE` bytes.
pub fn is_valid_renew_code(code: &str) -> bool {
    (1..=LONGEST_CODE).contains(&code.len()) && code.bytes().all(|c| c.is_ascii_alphanumeric())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Start {
    /// Opens the window. Everything that the app does not understand ends here as well.
    Window,
    /// Windows has started the app at the sign-in, so only the icon appears.
    Tray,
    Daily,
    /// Somebody pressed Renew in the notification with this code.
    Renew(String),
    /// The copy with administrator rights does the job of the old one.
    Resume {
        process: u32,
        user: String,
    },
    Quit,
    Uninstall,
    #[cfg(feature = "demo")]
    Demo,
}

impl Start {
    /// `options` are the ones after the name of the program.
    pub fn of(options: &[&str]) -> Self {
        match options {
            ["--tray"] => Self::Tray,
            ["--daily"] => Self::Daily,
            ["--link", address] => Self::of_link(address),
            ["--resume", process, user] => {
                process
                    .parse()
                    .map_or(Self::Window, |process| Self::Resume {
                        process,
                        user: (*user).into(),
                    })
            }
            ["--quit"] => Self::Quit,
            ["--uninstall"] => Self::Uninstall,
            #[cfg(feature = "demo")]
            ["--demo"] => Self::Demo,
            _ => Self::Window,
        }
    }

    /// Any program and any web page can open such a link, so only this exact form counts.
    fn of_link(address: &str) -> Self {
        match address.strip_prefix(RENEW_LINK_PREFIX) {
            Some(code) if is_valid_renew_code(code) => Self::Renew(code.into()),
            _ => Self::Window,
        }
    }

    /// What a running copy has to do in place of this one. With `--tray` it is nothing.
    pub fn message(&self) -> Option<Message> {
        match self {
            Self::Window => Some(Message::Show),
            Self::Daily => Some(Message::Daily),
            Self::Renew(code) => Some(Message::Renew(code.clone())),
            Self::Quit | Self::Uninstall => Some(Message::Quit),
            Self::Tray | Self::Resume { .. } => None,
            #[cfg(feature = "demo")]
            Self::Demo => None,
        }
    }
}

/// Everything that a copy can ask of the running one. Any program of the user can send these too,
/// also to a copy with administrator rights, so nothing that changes a login may be added here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    Show,
    Daily,
    /// Somebody pressed Renew in the notification with this code.
    Renew(String),
    Quit,
}

impl Message {
    /// The longest message in bytes: `renew`, a space and the code.
    pub const LONGEST: usize = 6 + LONGEST_CODE;

    pub fn to_bytes(&self) -> Vec<u8> {
        match self {
            Self::Show => b"show".to_vec(),
            Self::Daily => b"daily".to_vec(),
            Self::Renew(code) => format!("renew {code}").into_bytes(),
            Self::Quit => b"quit".to_vec(),
        }
    }

    /// Nothing if it is not exactly one of the four messages.
    pub fn of(bytes: &[u8]) -> Option<Self> {
        match std::str::from_utf8(bytes).ok()? {
            "show" => Some(Self::Show),
            "daily" => Some(Self::Daily),
            "quit" => Some(Self::Quit),
            other => {
                let code = other.strip_prefix("renew ")?;
                is_valid_renew_code(code).then(|| Self::Renew(code.into()))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_option_has_its_start() {
        for (options, start) in [
            (&[][..], Start::Window),
            (&["--tray"], Start::Tray),
            (&["--daily"], Start::Daily),
            (&["--quit"], Start::Quit),
            (&["--uninstall"], Start::Uninstall),
            (&["--link", "raswitcher:open"], Start::Window),
            (
                &["--link", "raswitcher:renew?code=a1B2"],
                Start::Renew("a1B2".into()),
            ),
            (
                &["--resume", "4711", "S-1-5-21-1"],
                Start::Resume {
                    process: 4711,
                    user: "S-1-5-21-1".into(),
                },
            ),
        ] {
            assert_eq!(Start::of(options), start, "{options:?}");
        }
    }

    #[test]
    fn everything_else_opens_the_window() {
        for options in [
            &["--unknown"][..],
            &["--tray", "--daily"],
            &["--link"],
            &["--link", ""],
            &["--link", "raswitcher:renew"],
            &["--link", "raswitcher:renew?code="],
            &["--link", "raswitcher:renew?code=a&b=c"],
            &["--link", "raswitcher:renew?code=a", "--uninstall"],
            &["--link", "https://example.com/renew?code=a"],
            &["--resume", "no number", "S-1-5-21-1"],
            &["--resume", "4711"],
        ] {
            assert_eq!(Start::of(options), Start::Window, "{options:?}");
        }
        let long = format!("raswitcher:renew?code={}", "a".repeat(LONGEST_CODE + 1));
        assert_eq!(Start::of(&["--link", &long]), Start::Window);
    }

    #[test]
    fn a_message_arrives_as_it_was_sent() {
        let longest = Message::Renew("a".repeat(LONGEST_CODE));
        assert_eq!(longest.to_bytes().len(), Message::LONGEST);
        for message in [Message::Show, Message::Daily, Message::Quit, longest] {
            assert_eq!(Message::of(&message.to_bytes()), Some(message));
        }
    }

    #[test]
    fn an_unknown_or_damaged_message_is_nothing() {
        let too_long = format!("renew {}", "a".repeat(LONGEST_CODE + 1));
        for bytes in [
            &b""[..],
            b"Show",
            b"show ",
            b"show\0",
            b"showquit",
            b"quit\nshow",
            b"renew",
            b"renew ",
            b"renew a b",
            b"renew --uninstall",
            b"switch Steam",
            b"\xffshow",
            too_long.as_bytes(),
        ] {
            assert_eq!(Message::of(bytes), None, "{bytes:?}");
        }
    }

    #[test]
    fn a_new_copy_passes_its_request_on() {
        for (options, message) in [
            (&[][..], Some(Message::Show)),
            (&["--tray"], None),
            (&["--daily"], Some(Message::Daily)),
            (&["--link", "raswitcher:open"], Some(Message::Show)),
            (
                &["--link", "raswitcher:renew?code=a1B2"],
                Some(Message::Renew("a1B2".into())),
            ),
            (&["--quit"], Some(Message::Quit)),
            (&["--uninstall"], Some(Message::Quit)),
        ] {
            assert_eq!(Start::of(options).message(), message, "{options:?}");
        }
    }
}
