use std::fs;
use std::io::{self, Read};
use std::path::Path;
use std::time::{Duration, SystemTime};

use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use raswitcher_core::vault::archive;
use serde::Deserialize;
use serde_json::{Value, json};
use tar::{Archive, Builder, EntryType, Header};

use super::Answer;

/// The same as `portFile` in `port/doors/internal/security/doors_vault.go`.
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct File {
    name: String,
    kind: String,
    text: String,
    time: u64,
    mode: u32,
}

pub fn call(function: &str, args: &[Value]) -> Option<Answer> {
    let [Value::String(files)] = args else {
        return None;
    };
    let call = match function {
        "PortPackDir" => pack,
        "PortUnpackDir" => unpack,
        _ => return None,
    };
    let Ok(files) = serde_json::from_str::<Vec<File>>(files) else {
        return Some(Err("not a list of files".into()));
    };
    Some(call(&files).map(|list| json!(list)))
}

fn pack(files: &[File]) -> Result<Vec<String>, String> {
    let folder = tempfile::tempdir().unwrap();
    for file in files {
        let path = folder.path().join(&file.name);
        if file.kind == "dir" {
            fs::create_dir_all(path).unwrap();
        } else {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, &file.text).unwrap();
        }
    }
    for file in files.iter().rev() {
        set_time_and_mode(&folder.path().join(&file.name), file);
    }
    let (packed, contents) =
        archive::pack(folder.path(), Vec::new()).map_err(|_| "cannot be packed")?;
    assert_eq!(archive::test(&packed[..]).unwrap(), contents);

    let mut archive = Archive::new(GzDecoder::new(&packed[..]));
    let mut list = Vec::new();
    for entry in archive.entries().unwrap() {
        let mut entry = entry.unwrap();
        let mut text = String::new();
        entry.read_to_string(&mut text).unwrap();
        let header = entry.header();
        list.push(format!(
            "{} {:o} {} {} {text}",
            char::from(header.entry_type().as_byte()),
            header.mode().unwrap(),
            header.mtime().unwrap(),
            String::from_utf8(entry.path_bytes().into_owned()).unwrap(),
        ));
    }
    Ok(list)
}

fn set_time_and_mode(path: &Path, file: &File) {
    let mut options = fs::File::options();
    if file.kind == "dir" {
        options.read(true);
        // Windows opens a folder only with this flag, and here only to change its times.
        #[cfg(windows)]
        std::os::windows::fs::OpenOptionsExt::custom_flags(
            std::os::windows::fs::OpenOptionsExt::access_mode(&mut options, 0x100),
            0x0200_0000,
        );
    } else {
        options.write(true);
    }
    let time = SystemTime::UNIX_EPOCH + Duration::from_nanos(file.time);
    options.open(path).unwrap().set_modified(time).unwrap();
    let mut permissions = fs::metadata(path).unwrap().permissions();
    #[cfg(unix)]
    std::os::unix::fs::PermissionsExt::set_mode(&mut permissions, file.mode);
    #[cfg(windows)]
    permissions.set_readonly(file.mode & 0o200 == 0);
    fs::set_permissions(path, permissions).unwrap();
}

fn unpack(files: &[File]) -> Result<Vec<String>, String> {
    let folder = tempfile::tempdir().unwrap();
    let target = folder.path().join("login");
    match archive::unpack(&archive_of(files)[..], &target) {
        Ok(_) => {}
        Err(e) if e.to_string().starts_with("unsafe path") => return Err(e.to_string()),
        Err(_) => return Err("cannot be unpacked".into()),
    }
    let mut list = Vec::new();
    if target.exists() {
        list_folder(&target, "", &mut list);
    }
    Ok(list)
}

/// Writes the names as they are, also those that `tar` itself refuses.
fn archive_of(files: &[File]) -> Vec<u8> {
    let mut builder = Builder::new(GzEncoder::new(Vec::new(), Compression::fast()));
    for file in files {
        let mut header = Header::new_ustar();
        let (kind, text) = match file.kind.as_str() {
            "file" => (EntryType::Regular, file.text.as_str()),
            "dir" => (EntryType::Directory, ""),
            "symlink" => (EntryType::Symlink, ""),
            "link" => (EntryType::Link, ""),
            other => panic!("{other}"),
        };
        header.set_entry_type(kind);
        header.set_mode(file.mode);
        header.set_mtime(file.time / 1_000_000_000);
        header.set_size(text.len() as u64);
        header.set_cksum();
        let path = [("path", file.name.as_bytes())];
        builder.append_pax_extensions(path).unwrap();
        builder.append(&header, text.as_bytes()).unwrap();
    }
    builder.into_inner().and_then(GzEncoder::finish).unwrap()
}

fn list_folder(folder: &Path, inside: &str, list: &mut Vec<String>) {
    let mut entries: Vec<_> = fs::read_dir(folder)
        .and_then(Iterator::collect::<io::Result<_>>)
        .unwrap();
    entries.sort_by_key(fs::DirEntry::file_name);
    for entry in entries {
        let name = format!("{inside}{}", entry.file_name().into_string().unwrap());
        if entry.path().is_dir() {
            list.push(format!("dir {name}"));
            list_folder(&entry.path(), &format!("{name}/"), list);
        } else {
            let text = fs::read_to_string(entry.path()).unwrap();
            list.push(format!("file {name} {text}"));
        }
    }
}
