//! The launcher's own name and picture of the account that is signed in.
//!
//! Both are read while the login is saved, because later the launcher's files belong to another
//! account.

use std::path::{Path, PathBuf};

use super::Installed;
use super::launcher_data::{
    ea_name, ea_picture, geforce_now_name, json_name, rockstar_name, rockstar_picture, server,
};
use super::riot::is_riot_call;
use super::variables::{Reader, Variables, fill_in};
use crate::error::Result;
use crate::launcher::Picture;
use crate::{fsutil, paths};

/// The servers that `SECURITY.md` lists. Which one EA uses is not known yet, so EA accounts have no
/// picture.
pub const SERVERS: [&str; 4] = [
    "raw.communitydragon.org",
    "avatars.ubisoft.com",
    "cdn.discordapp.com",
    "prod-avatars.akamaized.net",
];

/// Stands for the largest file in a folder.
const LARGEST: &str = "%LARGEST%";

impl Installed<'_> {
    /// The name that the launcher shows. Nothing if its files do not say it.
    pub fn account_name(&self) -> Result<Option<String>> {
        let extras = &self.recipe.extras;
        let reader = self.reader(None);
        let variables = self.values(&reader, None);
        let first = &extras.built_in_username_file;
        let files = patterns(
            &reader,
            &variables,
            first,
            &extras.built_in_username_file_fallbacks,
        );
        let files: Vec<_> = files.iter().map(String::as_str).collect();
        let name = if !extras.built_in_username_json_path.trim().is_empty() {
            let id_path = extras.built_in_username_json_match_path.trim();
            let id = match id_path {
                "" => String::new(),
                _ => self.unique_id()?,
            };
            let account = (!id_path.is_empty()).then_some((id_path, &*id));
            json_name(&files, &extras.built_in_username_json_path, account)?
        } else {
            match self.key {
                "EA Desktop" => ea_name(&files, &self.user_files(&reader, &variables))?,
                "GeForce Now" => geforce_now_name(&files)?,
                "Rockstar" => rockstar_name(&files)?,
                _ => reader.value(first, &variables).ok(),
            }
        };
        Ok(name.filter(|name| !name.trim().is_empty()))
    }

    /// The picture of the account with this ID, if it is a file or on one of the [`SERVERS`].
    /// `icon` is what [`Self::riot_icon`] returned.
    pub fn picture(&self, id: &str, icon: Option<&str>) -> Option<Picture> {
        let is_allowed =
            |address: &str| server(address).is_some_and(|name| SERVERS.contains(&name));
        self.any_picture(id, icon)
            .filter(|picture| !matches!(picture, Picture::Url(address) if !is_allowed(address)))
    }

    /// The picture that the launcher's files name, also if it is on a server that is not allowed.
    pub fn any_picture(&self, id: &str, icon: Option<&str>) -> Option<Picture> {
        let mut reader = self.reader(None);
        reader.context.unique_id = id;
        let variables = self.values(&reader, icon);
        let extras = &self.recipe.extras;
        let named = file_named_in(
            &reader.expand(&extras.profile_pic_from_file),
            &extras.profile_pic_regex,
        );
        if let Some(file) = named {
            return Some(Picture::File(file));
        }
        let place = fill_in(extras.profile_pic_path.trim(), &variables);
        let picture = if is_address(&place) {
            Some(Picture::Url(reader.expand(&place)))
        } else {
            let of_files = || largest_file(&reader, &place).map(Picture::File);
            self.built_in_picture(&reader, &variables).or_else(of_files)
        };
        picture.filter(|picture| !matches!(picture, Picture::File(file) if !file.is_file()))
    }

    fn built_in_picture(&self, reader: &Reader, variables: &Variables) -> Option<Picture> {
        let extras = &self.recipe.extras;
        let first = &extras.built_in_profile_image_file;
        let others = &extras.built_in_profile_image_file_fallbacks;
        let files = patterns(reader, variables, first, others);
        let files: Vec<_> = files.iter().map(String::as_str).collect();
        let address = match self.key {
            "EA Desktop" => ea_picture(&files, &self.user_files(reader, variables)),
            "Rockstar" => rockstar_picture(&files),
            _ if names_empty_variable(first, variables) => return None,
            _ => Ok(files.first().cloned().map(str::to_owned)),
        };
        // An account without a picture is a normal one.
        let place = address.ok()??;
        Some(match place.trim() {
            "" => return None,
            place if is_address(place) => Picture::Url(place.into()),
            place => Picture::File(place.into()),
        })
    }

    /// The files in which the EA app names its accounts.
    fn user_files(&self, reader: &Reader, variables: &Variables) -> String {
        pattern(reader, variables, &self.recipe.extras.built_in_user_id)
    }

    fn values(&self, reader: &Reader, icon: Option<&str>) -> Variables {
        let mut variables = reader.variables();
        if let Some((name, _)) = self.riot_call() {
            variables.insert(name.trim().to_lowercase(), icon.unwrap_or_default().into());
        }
        reader.add_user_id(self.key, &mut variables);
        variables
    }

    /// The ID of the account that is signed in to the Riot Client, and the number of its picture.
    /// Only the running client knows it.
    pub fn riot_icon(&self) -> Option<(String, String)> {
        let (_, call) = self.riot_call()?;
        let id = self.unique_id().ok()?;
        let icon = self.riot_value(call, &id).ok()?;
        Some((id, icon))
    }

    fn riot_call(&self) -> Option<(&String, &String)> {
        let mut variables = self.recipe.extras.variables.iter();
        variables.find(|(_, text)| is_riot_call(text))
    }
}

fn patterns(reader: &Reader, variables: &Variables, first: &str, others: &[String]) -> Vec<String> {
    let all = std::iter::once(first).chain(others.iter().map(String::as_str));
    all.filter(|text| !text.trim().is_empty())
        .map(|text| pattern(reader, variables, text))
        .collect()
}

fn pattern(reader: &Reader, variables: &Variables, text: &str) -> String {
    fill_in(&reader.expand(text), variables)
}

pub fn is_address(text: &str) -> bool {
    let text = text.trim().to_ascii_lowercase();
    text.starts_with("http://") || text.starts_with("https://")
}

/// Whether the text would become half an address.
pub fn names_empty_variable(text: &str, variables: &Variables) -> bool {
    let mut empty = variables
        .iter()
        .filter(|(_, value)| value.trim().is_empty());
    empty.any(|(name, _)| text.contains(&format!("%{name}%")))
}

/// The first existing file whose path stands in one of the files.
pub fn file_named_in(files: &str, regex: &str) -> Option<PathBuf> {
    let regex = paths::recipe_regex(regex).ok()??;
    let files = fsutil::find(files).ok()?;
    files.into_iter().find_map(|file| {
        let text = std::fs::read(file).ok()?;
        let text = String::from_utf8_lossy(&text);
        let found = regex.captures(&text)?;
        let path = Path::new(found.get(usize::from(found.len() > 1))?.as_str().trim());
        path.is_file().then(|| path.to_owned())
    })
}

/// Fills in the placeholders of a path. For `%LARGEST%`, this is the largest file that fits.
pub fn largest_file(reader: &Reader, path: &str) -> Option<PathBuf> {
    let Some((folder, end)) = path.split_once(LARGEST) else {
        let path = reader.expand(path);
        return (!path.is_empty()).then(|| path.into());
    };
    // With a name at the end, because a separator there is lost when the path is cleaned.
    let (folder, _) = paths::split(&reader.expand(&format!("{folder}x")));
    let files = fsutil::find(&paths::join(&folder, &format!("*{end}"))).ok()?;
    let mut largest = (0, None);
    for file in files {
        let size = file.metadata().map_or(0, |found| found.len());
        if size > largest.0 && file.is_file() {
            largest = (size, Some(file));
        }
    }
    largest.1
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::os::fake::Fake;
    use crate::recipe::catalog::{Extras, Recipe};

    /// The picture of a recipe with this place: any one, and the one that the app uses.
    fn pictures(place: &str) -> [Option<Picture>; 2] {
        let recipe = Recipe {
            extras: Extras {
                profile_pic_path: place.into(),
                ..Extras::default()
            },
            ..Recipe::default()
        };
        let installed = Installed {
            key: "Example",
            recipe: &recipe,
            folder: "",
            system: &Fake::new("/pc"),
        };
        [
            installed.any_picture("1", None),
            installed.picture("1", None),
        ]
    }

    #[test]
    fn the_largest_file_of_the_folder_itself_is_the_picture() {
        let root = tempfile::tempdir().unwrap();
        let user = root.path().join("user");
        std::fs::create_dir_all(user.join("folder.jpg")).unwrap();
        for (file, content) in [
            ("../above.jpg", "123456"),
            ("a.jpg", "1"),
            ("b.jpg", "1234"),
            ("c.jpg", "5678"),
            ("d.png", "12345"),
        ] {
            std::fs::write(user.join(file), content).unwrap();
        }
        let largest = user.join("%LARGEST%.jpg");
        let picture = Some(Picture::File(user.join("b.jpg")));
        assert_eq!(pictures(&largest.to_string_lossy())[1], picture);
    }

    #[test]
    fn a_picture_that_is_no_file_is_none() {
        let root = tempfile::tempdir().unwrap();
        for place in [root.path(), &root.path().join("none.jpg")] {
            assert_eq!(pictures(&place.to_string_lossy()), [None, None]);
        }
    }

    #[test]
    fn only_known_servers_are_asked() {
        let picture = |address: &str| {
            let [any, used] = pictures(address);
            assert!(any.is_some(), "{address}");
            used
        };
        let known = "https://avatars.ubisoft.com/1.png";
        assert_eq!(picture(known), Some(Picture::Url(known.into())));
        for address in [
            "http://avatars.ubisoft.com/1.png",
            "https://example.com/1.png",
            "https://avatars.ubisoft.com.example.com/1.png",
            "https://avatars.ubisoft.com@example.com/1.png",
            "https://example.com/avatars.ubisoft.com/1.png",
            "https://avatars.ubisoft.com",
        ] {
            assert_eq!(picture(address), None, "{address}");
        }
    }
}
