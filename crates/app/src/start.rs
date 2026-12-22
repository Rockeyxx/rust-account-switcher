//! The start options as data.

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
        match address.strip_prefix("raswitcher:renew?code=") {
            Some(code) if !code.is_empty() && code.chars().all(|c| c.is_ascii_alphanumeric()) => {
                Self::Renew(code.into())
            }
            _ => Self::Window,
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
    }
}
