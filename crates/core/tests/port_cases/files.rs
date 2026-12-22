use std::fs::{self, File};
use std::path::Path;
use std::time::{Duration, SystemTime};

use serde_json::Value;
use tempfile::TempDir;

use super::environment::Environment;

/// Stands for the test folder in the arguments and results of a recorded call.
const ROOT: &str = "{root}";

/// A test folder with the files of a recorded call. In Go, `NewPortFiles` makes the same one and
/// explains the entries.
pub struct Files(TempDir);

impl Files {
    pub fn new(entries: &Value) -> Option<Self> {
        let folder = tempfile::tempdir().unwrap();
        let entries: Option<Vec<String>> = serde_json::from_value(entries.clone()).ok()?;
        // 2026-01-31
        let mut time = SystemTime::UNIX_EPOCH + Duration::from_secs(1_769_817_600);
        for entry in entries.unwrap_or_default() {
            let age = Duration::from_secs(3600);
            match entry.split_once('=') {
                None => fs::create_dir_all(folder.path().join(entry)).unwrap(),
                Some((name, content)) => write(&folder.path().join(name), content, time),
            }
            time -= age;
        }
        Some(Self(folder))
    }

    fn root(&self) -> &str {
        self.0.path().to_str().unwrap()
    }

    /// Puts the real folder into an argument.
    pub fn put_in(&self, text: &str) -> String {
        text.replace(ROOT, self.root())
    }

    pub fn environment(&self, variables: &Value) -> Option<Environment> {
        let mut variables = variables.clone();
        for variable in variables.as_object_mut()?.values_mut() {
            *variable = self.put_in(variable.as_str()?).into();
        }
        Environment::read(&variables)
    }

    /// Takes the real folder out of a result, also where `{:?}` has written it.
    pub fn take_out(&self, text: &str) -> String {
        text.replace(&self.root().replace('\\', r"\\"), ROOT)
            .replace(self.root(), ROOT)
    }
}

fn write(path: &Path, content: &str, time: SystemTime) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    match content.strip_prefix('@') {
        Some(source) => {
            let (source, damages) = source.split_once('|').unwrap_or((source, ""));
            let source = Path::new("tests/files").join(source);
            if source.is_dir() {
                return copy_folder(&source, path);
            }
            fs::write(path, damage(fs::read(source).unwrap(), damages)).unwrap();
        }
        None => fs::write(path, content).unwrap(),
    }
    let file = File::options().write(true).open(path).unwrap();
    file.set_modified(time).unwrap();
}

fn damage(mut data: Vec<u8>, damages: &str) -> Vec<u8> {
    for damage in damages.split('|').filter(|damage| !damage.is_empty()) {
        let parts: Vec<_> = damage.split(':').collect();
        let number = parts[1].parse().unwrap();
        match parts[0] {
            "cut" => data.truncate(number),
            "set" => {
                let bytes = bytes(parts[2]);
                data[number..][..bytes.len()].copy_from_slice(&bytes);
            }
            _ => panic!("{damage}"),
        }
    }
    data
}

/// Reads a text such as `0d05`.
pub fn bytes(hex: &str) -> Vec<u8> {
    let byte = |at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap();
    (0..hex.len()).step_by(2).map(byte).collect()
}

fn copy_folder(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let to = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_folder(&entry.path(), &to);
        } else {
            fs::write(to, fs::read(entry.path()).unwrap()).unwrap();
        }
    }
}
