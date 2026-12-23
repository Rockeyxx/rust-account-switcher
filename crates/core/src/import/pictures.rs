//! Finds the picture of an account in TcNo's folder.
//!
//! Version 4 marks a picture that the user has chosen. The C# version did not, and saved a default
//! picture for an account without one. Its pictures stay where they are when version 4 takes over the
//! accounts.

use std::fs;
use std::path::{Path, PathBuf};

use crate::picture::MAX_BYTES;
use crate::recipe::catalog::CATALOG;
use crate::recipe::unique_id::sha1_hex;

/// Pictures that can be shown, in the order in which version 4 looks for them. It also has films.
const ENDS: [&str; 5] = ["jpg", "jpeg", "png", "webp", "gif"];
/// The same for the C# version.
const OLDER_ENDS: [&str; 2] = ["png", "jpg"];

/// Every version of the default pictures in TcNo's history, as Git names them.
const DEFAULTS: [&str; 13] = [
    "076a2cce0266615cb0433a5d5525bddb480f2de6", // RiotDefault.png
    "44eea42177a5480c10e1b97d2dee97618b9367a2", // BattleNetDefault.webp
    "459881d79bf47e4492c703b08dcda8f653b4b0ce", // EpicDefault.webp
    "46627592104b766562d6afa158ef7cd26166814e", // RiotDefault.webp
    "7081237d006387d979889defaf433976c33be4f8", // BasicDefault.png
    "7395bbf343178025b1ac5ac36439273a8afff397", // BattleNetDefault.png
    "7fcb8207c5f427a1a368da7fb97d9f0d1c954574", // BasicDefault.webp
    "a4aa2c081d31fdd2833de823a04fbb7ea8721448", // DiscordDefault.png
    "b02612813e1dbaec5ca7922ea5911ad2e5734457", // QuestionMark.webp
    "cf6d01e1210fb06ef6943d28dd145de85edb87c6", // EpicDefault.png
    "e910aba8ba6eb95c7a0d9f12b6031830d446a8cd", // battleNetDefault.jpg
    "eff07003bc0db55241abb435221a6b958a7ef12b", // QuestionMark.jpg
    "fa966d3cfc8fddd7410833391588edc314bd0b61", // BasicDefault.png and DiscordDefault.png
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedPicture {
    pub file: PathBuf,
    /// Whether it becomes the user's own picture, which stays until the user changes it. If not, the
    /// launcher's current one takes its place later.
    pub own: bool,
}

/// `launcher` is TcNo's name for it, and `id` the one in its list.
pub fn find(data: &str, launcher: &str, id: &str) -> Option<SavedPicture> {
    let images = Path::new(data).join("wwwroot").join("img");
    let profiles = images.join("profiles");
    let (name, older_name) = (folder_name(launcher), older_file_name(launcher));
    let folder = profiles.join(&name);
    let mut found = Vec::new();

    let id = id.trim();
    if !id.is_empty() && !id.contains(['/', '\\', ':']) {
        let pictures = ENDS.map(|end| folder.join(format!("{id}.{end}")));
        if is_file(&folder.join(format!("{id}.manual_profile"))) {
            let file = pictures.into_iter().find(|file| is_file(file))?;
            return Some(SavedPicture { file, own: true });
        }
        let own = !has_source(launcher);
        found.extend(pictures.map(|file| SavedPicture { file, own }));
    }

    let own = match older_name.eq_ignore_ascii_case(&name) {
        // Windows has one folder for both versions.
        true => !has_source(launcher),
        false => !had_source(launcher),
    };
    // It loads and saves some pictures under different names.
    for id in [id.replace('#', "-"), id.to_owned()] {
        let id = older_file_name(&id);
        if !id.is_empty() {
            let folder = profiles.join(&older_name);
            let pictures = OLDER_ENDS.map(|end| folder.join(format!("{id}.{end}")));
            found.extend(pictures.map(|file| SavedPicture { file, own }));
        }
    }

    let defaults = [
        images.join("BasicDefault.png"),
        images
            .join("platform")
            .join(format!("{older_name}Default.png")),
    ];
    let is_picture = |found: &SavedPicture| is_file(&found.file) && !is_default(found, &defaults);
    found.into_iter().find(is_picture)
}

/// Whether RASwitcher finds the launcher's own picture. The server of EA's pictures is not known.
fn has_source(launcher: &str) -> bool {
    let extras = CATALOG.recipe(launcher).map(|recipe| &recipe.extras);
    let has_path = extras.is_ok_and(|extras| {
        let places = [
            &extras.profile_pic_path,
            &extras.profile_pic_from_file,
            &extras.built_in_profile_image_file,
        ];
        places.into_iter().any(|place| !place.trim().is_empty())
    });
    launcher == "Steam" || has_path && launcher != "EA Desktop"
}

/// The same for the C# version, of the launchers whose pictures it keeps in another folder than
/// version 4.
fn had_source(launcher: &str) -> bool {
    ["GOG Galaxy", "Discord Canary", "Discord PTB"].contains(&launcher)
}

/// The user can have replaced TcNo's default pictures. New accounts then got copies of those.
fn is_default(picture: &SavedPicture, defaults: &[PathBuf]) -> bool {
    let size = |file: &Path| file.metadata().map(|about| about.len()).ok();
    let this = size(&picture.file);
    if this.is_none_or(|size| size > MAX_BYTES) {
        return false;
    }
    let Ok(content) = fs::read(&picture.file) else {
        return false;
    };
    let mut same_size = defaults.iter().filter(|file| size(file) == this);
    let of_git = [format!("blob {}\0", content.len()).as_bytes(), &content].concat();
    same_size.any(|file| fs::read(file).is_ok_and(|default| default == content))
        || DEFAULTS.contains(&&*sha1_hex(&of_git))
}

/// Not a link, which could lead anywhere.
fn is_file(path: &Path) -> bool {
    let found = path.symlink_metadata();
    found.is_ok_and(|found| found.is_file())
}

/// The folder in which version 4 keeps the pictures of a launcher.
fn folder_name(launcher: &str) -> String {
    let name = launcher.trim().to_lowercase();
    let name = name.chars().filter_map(|c| match c {
        ' ' | '/' | '\\' => Some('_'),
        c if c.is_alphanumeric() || "-_".contains(c) => Some(c),
        _ => None,
    });
    name.collect()
}

/// The C# version leaves out what Windows does not allow in the name of a file.
fn older_file_name(name: &str) -> String {
    let is_refused = |c: char| c < ' ' || "\"<>|:*?\\/".contains(c);
    name.replace(is_refused, "")
}
