//! Reads made-up folders of TcNo Account Switcher, one of version 4 and one of the C# version. They
//! must stay as they are.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use raswitcher_core::import::riot::{Login, convert};
use raswitcher_core::import::{find, index};
use raswitcher_core::os::fake::Fake;
use raswitcher_core::recipe::catalog::CATALOG;
use tempfile::TempDir;

/// A PC on which TcNo has the data from `tests/files/tcno/<version>` in its usual folder.
struct Pc {
    root: TempDir,
    system: Fake,
    data: PathBuf,
}

impl Pc {
    fn new(version: &str) -> Self {
        let root = tempfile::tempdir().unwrap();
        let roaming = root.path().join("Roaming");
        let data = roaming.join("TcNo Account Switcher");
        copy(&Path::new("tests/files/tcno").join(version), &data);
        let system = Fake::new(root.path());
        for name in ["AppData", "XDG_CONFIG_HOME"] {
            system.set_variable(name, roaming.to_str().unwrap());
        }
        Self { root, system, data }
    }

    fn data(&self) -> &str {
        self.data.to_str().unwrap()
    }

    /// Every file and folder with its content and time.
    fn all(&self) -> BTreeMap<PathBuf, (Option<Vec<u8>>, SystemTime)> {
        let mut found = BTreeMap::new();
        let mut folders = vec![self.root.path().to_owned()];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                let time = path.metadata().unwrap().modified().unwrap();
                let content = path.is_file().then(|| fs::read(&path).unwrap());
                if content.is_none() {
                    folders.push(path.clone());
                }
                found.insert(path, (content, time));
            }
        }
        found
    }
}

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let to = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy(&entry.path(), &to);
        } else {
            fs::write(to, fs::read(entry.path()).unwrap()).unwrap();
        }
    }
}

fn texts(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    let owned = |(id, text): &(&str, &str)| ((*id).to_owned(), (*text).to_owned());
    pairs.iter().map(owned).collect()
}

/// Finds the folder, reads the accounts of Battle.net and opens the login of each one.
fn read_all(pc: &Pc) -> (index::List, Vec<String>) {
    let before = pc.all();
    let data = find(None, &pc.system).unwrap();
    assert_eq!(Path::new(&data), pc.data);
    let list = index::read(&data, "BattleNet").unwrap();
    for (id, name) in &list.names {
        let folder = index::account_folder(&data, "BattleNet", name).unwrap();
        let login = fs::read_to_string(Path::new(&folder).join("email.json")).unwrap();
        assert_eq!(login, format!("\"{id}\""));
    }
    let order = index::read_order(&data, "BattleNet").unwrap();
    assert_eq!(
        index::read(&data, "Discord").unwrap(),
        index::List::default()
    );
    assert!(pc.all() == before, "TcNo's folder has changed");
    (list, order)
}

#[test]
fn version_4() {
    let (list, order) = read_all(&Pc::new("version-4"));
    assert_eq!(
        list.names,
        texts(&[
            ("nova@example.com", "Nova"),
            ("kestrel@example.com", "Kestrel ゲーム"),
        ])
    );
    assert_eq!(
        list.last_used,
        texts(&[("nova@example.com", "2026-12-01T18:30:00Z")])
    );
    assert_eq!(order, ["kestrel@example.com", "nova@example.com"]);
}

#[test]
fn the_older_version() {
    let (list, order) = read_all(&Pc::new("csharp"));
    assert_eq!(
        list.names,
        texts(&[
            ("nova@example.com", "Nova#1234"),
            ("kestrel@example.com", "Kestrel"),
        ])
    );
    assert_eq!(list.last_used, texts(&[]));
    assert_eq!(order, ["nova@example.com"]);
}

#[test]
fn the_folder_can_be_somewhere_else() {
    let pc = Pc::new("version-4");
    // TcNo's settings stay in the usual folder.
    let chosen = pc.root.path().join("Games/TcNo Account Switcher");
    fs::create_dir_all(chosen.join("LoginCache")).unwrap();
    let settings = serde_json::json!({ "userDataPath": chosen }).to_string();
    let file = pc.data.join("TcNo-Acc-Switcher.settings.json");
    fs::write(&file, settings).unwrap();
    assert_eq!(
        find(None, &pc.system).as_deref().map(Path::new),
        Some(&*chosen)
    );

    // A portable copy counts before the usual folder.
    let program = pc.root.path().join("Portable");
    let portable = program.join("TcNo Account Switcher");
    fs::create_dir_all(portable.join("LoginCache")).unwrap();
    fs::write(&file, "{}").unwrap();
    let found = find(program.to_str(), &pc.system);
    assert_eq!(found.as_deref().map(Path::new), Some(&*portable));
    assert_eq!(find(None, &pc.system).as_deref(), Some(pc.data()));

    // Without saved logins there is nothing to import.
    fs::remove_dir_all(pc.data.join("LoginCache")).unwrap();
    assert_eq!(find(None, &pc.system), None);
}

#[test]
fn an_older_riot_login() {
    let pc = Pc::new("csharp");
    let before = pc.all();
    let list = index::read(pc.data(), "Riot Games").unwrap();
    assert_eq!(list.names, texts(&[("0123456789abcdef", "Nova")]));
    let saved = index::account_folder(pc.data(), "Riot Games", "Nova").unwrap();
    let recipe = CATALOG.recipe("Riot Games").unwrap();
    let convert = |saved: &Path, id: &str, into: &TempDir| {
        convert(saved, id, &list.names, &recipe.unique_id_file, into.path()).unwrap()
    };

    let into = tempfile::tempdir().unwrap();
    let login = convert(Path::new(&saved), "0123456789abcdef", &into);
    assert_eq!(login, Login::Converted("made-up-nova".into()));
    let text = |name: &str| fs::read_to_string(into.path().join(name)).unwrap();
    // The names that today's recipe wants.
    for name in recipe.login_files.values() {
        let name = name.replace('\\', "/");
        let is_there = into.path().join(&name).exists();
        assert_eq!(
            is_there,
            name != "Data/RiotClientPrivateSettings.yaml",
            "{name}"
        );
    }
    assert_eq!(text("Data/Cookies/Cookies"), "cookies");
    assert_eq!(text("Data/Sessions/session"), "session");
    assert_eq!(fs::read_dir(into.path().join("Config")).unwrap().count(), 1);
    assert_eq!(fs::read_dir(into.path()).unwrap().count(), 2);

    // The new files need nothing more.
    let nothing = tempfile::tempdir().unwrap();
    let login = convert(into.path(), "made-up-nova", &nothing);
    assert_eq!(login, Login::Current);
    assert_eq!(fs::read_dir(nothing.path()).unwrap().count(), 0);

    assert!(pc.all() == before, "TcNo's folder has changed");
}
