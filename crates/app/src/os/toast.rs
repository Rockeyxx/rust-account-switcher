//! Windows toast notification XML builder and sender.
//!
//! Building the XML needs no Windows APIs so it is tested on Linux as well. Sending uses WinRT
//! `ToastNotificationManager` under the app ID registered by the installer.

use std::fmt;
use std::path::Path;

pub use crate::start::{OPEN_LINK, RENEW_LINK_PREFIX, is_valid_renew_code};

/// AppUserModelID registered by `installer/raswitcher.iss` on the Start menu shortcut.
pub const APP_ID: &str = "Rockeyxx.RASwitcher";
/// Group of all notifications of the app.
pub const TOAST_GROUP: &str = "raswitcher";

/// What the primary button of a notification opens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ToastAction {
    /// Opens `raswitcher:renew?code=<code>`. Only ASCII letters and digits are accepted.
    Renew { label: String, code: String },
    /// Opens `raswitcher:open` (used by the example notification in Settings).
    Open { label: String },
    /// No primary button (for example, when Steam refused the login).
    None,
}

impl ToastAction {
    /// A new notification replaces the earlier one with the same tag. So a new warning replaces the
    /// old one, whose code does not work any more, but nothing replaces a refused login or takes the
    /// button of a warning away.
    pub fn tag(&self) -> &'static str {
        match self {
            Self::Renew { .. } => "login-warning",
            Self::Open { .. } => "example",
            Self::None => "login-refused",
        }
    }
}

/// Finished content for a Windows toast notification.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Toast<'a> {
    pub title: &'a str,
    pub body: &'a str,
    pub picture: Option<&'a Path>,
    pub action: ToastAction,
    pub dismiss: &'a str,
}

/// Failure when building or showing a notification. Contains no name, address, code, or path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToastError {
    /// The renewal code is empty or contains non-alphanumeric characters.
    InvalidCode,
    /// Windows returned an error HRESULT while parsing the XML or showing the toast.
    Windows { hresult: i32 },
}

impl fmt::Display for ToastError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidCode => f.write_str("invalid renewal code"),
            Self::Windows { hresult } => write!(f, "windows toast error 0x{hresult:08X}"),
        }
    }
}

impl std::error::Error for ToastError {}

/// Builds the `ToastGeneric` XML document for Windows notifications.
pub fn build_toast_xml(toast: &Toast<'_>) -> Result<String, ToastError> {
    let action_xml = match &toast.action {
        ToastAction::Renew { label, code } => {
            if !is_valid_renew_code(code) {
                return Err(ToastError::InvalidCode);
            }
            format!(
                r#"<action content="{}" arguments="{RENEW_LINK_PREFIX}{code}" activationType="protocol"/>"#,
                escape_xml_attr(label)
            )
        }
        ToastAction::Open { label } => format!(
            r#"<action content="{}" arguments="{OPEN_LINK}" activationType="protocol"/>"#,
            escape_xml_attr(label)
        ),
        ToastAction::None => String::new(),
    };

    let image_xml = match toast.picture {
        Some(path) => format!(
            r#"<image placement="appLogoOverride" src="{}"/>"#,
            escape_xml_attr(&file_uri(path))
        ),
        None => String::new(),
    };

    let title = escape_xml_text(toast.title);
    let body = escape_xml_text(toast.body);
    let dismiss = escape_xml_attr(toast.dismiss);

    Ok(format!(
        r#"<toast launch="{OPEN_LINK}" activationType="protocol"><visual><binding template="ToastGeneric">{image_xml}<text>{title}</text><text>{body}</text></binding></visual><actions>{action_xml}<action content="{dismiss}" arguments="dismiss" activationType="system"/></actions></toast>"#
    ))
}

/// Escapes text for an XML element body and drops characters forbidden by XML 1.0.
pub fn escape_xml_text(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars().filter(|c| is_valid_xml_char(*c)) {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Escapes text for a double-quoted XML attribute value and drops invalid XML 1.0 characters.
pub fn escape_xml_attr(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars().filter(|c| is_valid_xml_char(*c)) {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

fn is_valid_xml_char(ch: char) -> bool {
    matches!(
        ch,
        '\t' | '\n' | '\r' | ' '..='\u{D7FF}' | '\u{E000}'..='\u{FFFD}' | '\u{10000}'..='\u{10FFFF}'
    )
}

/// Converts a local or UNC path into a percent-encoded `file:` URI for toast images.
pub fn file_uri(path: &Path) -> String {
    let raw = path.to_string_lossy();
    let normalized = super::strip_verbatim_prefix(&raw);
    let slashes = normalized.replace('\\', "/");

    let mut out = String::with_capacity(8 + slashes.len());
    let rest = if let Some(unc) = slashes.strip_prefix("//") {
        out.push_str("file://");
        unc
    } else if let Some(posix) = slashes.strip_prefix('/') {
        out.push_str("file:///");
        posix
    } else {
        out.push_str("file:///");
        slashes.as_str()
    };

    // Preserve a Windows drive colon (such as `C:/`) without encoding it.
    let bytes = rest.as_bytes();
    let start = if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        out.push(bytes[0] as char);
        out.push(':');
        2
    } else {
        0
    };

    for &b in &bytes[start..] {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~' | b'/') {
            out.push(b as char);
        } else {
            use fmt::Write as _;
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

#[cfg(windows)]
pub use imp::show_toast;

#[cfg(windows)]
mod imp {
    use windows::{
        Data::Xml::Dom::XmlDocument,
        UI::Notifications::{ToastNotification, ToastNotificationManager},
        core::HSTRING,
    };

    use super::{APP_ID, TOAST_GROUP, Toast, ToastError, build_toast_xml};

    fn map_err(err: windows::core::Error) -> ToastError {
        ToastError::Windows {
            hresult: err.code().0,
        }
    }

    // Do not pair this with `RoUninitialize`: `windows-core` initializes the MTA via
    // `CoIncrementMTAUsage` inside `load_factory` and caches activation factories in static
    // memory, so tearing WinRT down can leave dangling pointers to unloaded DLLs.
    pub(super) fn create_notification(
        xml: &str,
        tag: &str,
    ) -> Result<ToastNotification, ToastError> {
        let doc = XmlDocument::new().map_err(map_err)?;
        doc.LoadXml(&HSTRING::from(xml)).map_err(map_err)?;
        let notification = ToastNotification::CreateToastNotification(&doc).map_err(map_err)?;
        notification.SetTag(&HSTRING::from(tag)).map_err(map_err)?;
        notification
            .SetGroup(&HSTRING::from(TOAST_GROUP))
            .map_err(map_err)?;
        Ok(notification)
    }

    /// Shows a toast notification under `APP_ID`, replacing any earlier notification with the
    /// same tag and group.
    pub fn show_toast(toast: &Toast<'_>) -> Result<(), ToastError> {
        let xml = build_toast_xml(toast)?;
        let notification = create_notification(&xml, toast.action.tag())?;
        let notifier = ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(APP_ID))
            .map_err(map_err)?;
        notifier.Show(&notification).map_err(map_err)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_renew_toast_xml_with_picture_and_links() {
        let toast = Toast {
            title: "LAN spare: 12 days left",
            body: "Renew this Steam login before 21 July, or you will have to sign in again.",
            picture: Some(Path::new(r"C:\Apps\Test Folder\Pictures\a #1.png")),
            action: ToastAction::Renew {
                label: "Renew now".into(),
                code: "Ab12Cd34".into(),
            },
            dismiss: "Later",
        };
        let xml = build_toast_xml(&toast).unwrap();
        assert_eq!(
            xml,
            concat!(
                r#"<toast launch="raswitcher:open" activationType="protocol">"#,
                r#"<visual><binding template="ToastGeneric">"#,
                r#"<image placement="appLogoOverride" src="file:///C:/Apps/Test%20Folder/Pictures/a%20%231.png"/>"#,
                r#"<text>LAN spare: 12 days left</text>"#,
                r#"<text>Renew this Steam login before 21 July, or you will have to sign in again.</text>"#,
                r#"</binding></visual>"#,
                r#"<actions>"#,
                r#"<action content="Renew now" arguments="raswitcher:renew?code=Ab12Cd34" activationType="protocol"/>"#,
                r#"<action content="Later" arguments="dismiss" activationType="system"/>"#,
                r#"</actions></toast>"#,
            )
        );
    }

    #[test]
    fn example_toast_opens_window_and_refused_toast_omits_primary_action() {
        let example = build_toast_xml(&Toast {
            title: "LAN spare: 12 days left",
            body: "Example.",
            picture: None,
            action: ToastAction::Open {
                label: "Renew now".into(),
            },
            dismiss: "Later",
        })
        .unwrap();
        assert!(example.contains(r#"arguments="raswitcher:open""#));
        assert!(!example.contains("raswitcher:renew?code="));
        assert!(!example.contains("<image "));

        let refused = build_toast_xml(&Toast {
            title: "Coyote needs a new sign-in",
            body: "Steam refused this saved login. Open RASwitcher to sign in again.",
            picture: None,
            action: ToastAction::None,
            dismiss: "Close",
        })
        .unwrap();
        assert!(refused.contains(r#"launch="raswitcher:open""#));
        assert!(!refused.contains("raswitcher:renew?code="));
        assert!(
            refused.contains(
                r#"<action content="Close" arguments="dismiss" activationType="system"/>"#
            )
        );
    }

    #[test]
    fn escapes_xml_specials_keeps_unicode_and_never_cuts_email() {
        let name = "<A & B> \"q\" 's' 🎮 مرحبا\u{0000}\u{0007} very.long.address@example.com";
        let xml = build_toast_xml(&Toast {
            title: name,
            body: name,
            picture: None,
            action: ToastAction::Renew {
                label: "Renew & go \"now\"".into(),
                code: "z9".into(),
            },
            dismiss: "Later's <ok>",
        })
        .unwrap();
        assert!(xml.contains("&lt;A &amp; B&gt; \"q\" 's' 🎮 مرحبا very.long.address@example.com"));
        assert!(xml.contains(r#"content="Renew &amp; go &quot;now&quot;""#));
        assert!(xml.contains(r#"content="Later&apos;s &lt;ok&gt;""#));
        assert!(!xml.contains('\u{0000}'));
        assert!(!xml.contains('\u{0007}'));
    }

    #[test]
    fn rejects_invalid_renewal_codes_without_leaking_them() {
        for bad in ["", "a&b", "a b", "abc?x=1", "é", "a/b"] {
            let err = build_toast_xml(&Toast {
                title: "t",
                body: "b",
                picture: None,
                action: ToastAction::Renew {
                    label: "Renew".into(),
                    code: bad.into(),
                },
                dismiss: "Later",
            })
            .unwrap_err();
            assert_eq!(err, ToastError::InvalidCode);
            assert!(!err.to_string().contains(bad) || bad.is_empty());
        }
    }

    #[test]
    fn converts_windows_unc_verbatim_and_unicode_paths_to_file_uris() {
        assert_eq!(
            file_uri(Path::new(r"\\?\C:\Apps\A B\café.png")),
            "file:///C:/Apps/A%20B/caf%C3%A9.png"
        );
        assert_eq!(
            file_uri(Path::new(r"\\server\share\pic.png")),
            "file://server/share/pic.png"
        );
        assert_eq!(
            file_uri(Path::new(r"\\?\UNC\server\share\a&b.png")),
            "file://server/share/a%26b.png"
        );
        assert_eq!(file_uri(Path::new("/tmp/a%b.png")), "file:///tmp/a%25b.png");
    }

    #[cfg(windows)]
    #[test]
    fn windows_parses_toast_xml_and_creates_notification() {
        let xml = build_toast_xml(&Toast {
            title: "<A & B> \"q\" 's' 🎮 مرحبا very.long.address@example.com",
            body: "Renew this Steam login before 21 July, or you will have to sign in again.",
            picture: Some(Path::new(r"C:\Apps\Test Folder\café.png")),
            action: ToastAction::Renew {
                label: "Renew now".into(),
                code: "Ab12Cd34".into(),
            },
            dismiss: "Later",
        })
        .unwrap();

        // Create twice, each time on a brand-new thread, to verify cached WinRT factories remain
        // valid without manual RoInitialize/RoUninitialize calls.
        for run in 0..2 {
            let xml = xml.clone();
            std::thread::spawn(
                move || match imp::create_notification(&xml, "login-warning") {
                    Ok(notification) => {
                        assert_eq!(
                            notification.Tag().unwrap().to_string_lossy(),
                            "login-warning"
                        );
                        assert_eq!(notification.Group().unwrap().to_string_lossy(), TOAST_GROUP);
                    }
                    Err(ToastError::Windows { hresult })
                        if super::super::is_wine()
                            && matches!(hresult as u32, 0x80040154 | 0x80004001) =>
                    {
                        // REGDB_E_CLASSNOTREG or E_NOTIMPL under Wine.
                        eprintln!(
                            "skipping WinRT toast test under Wine (run {run}): 0x{hresult:08X}"
                        );
                    }
                    Err(err) => panic!("unexpected toast error (run {run}): {err}"),
                },
            )
            .join()
            .unwrap();
        }
    }
}
