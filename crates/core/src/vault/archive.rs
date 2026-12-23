//! Packs a folder into one stream and unpacks it, like `packDir` and `unpackDir` in TcNo.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime};

use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use tar::{Archive, Builder, EntryType, Header};

/// What went in or came out, to compare both.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Contents {
    pub entries: u64,
    pub bytes: u64,
}

/// Writes everything below `folder`, sorted by name, with its times. Links are not followed: a
/// folder with one in it cannot be packed.
pub fn pack<W: Write>(folder: &Path, to: W) -> io::Result<(W, Contents)> {
    let mut builder = Builder::new(GzEncoder::new(to, Compression::fast()));
    let mut contents = Contents::default();
    pack_folder(&mut builder, folder, Path::new(""), &mut contents)?;
    let to = builder.into_inner()?.finish()?;
    Ok((to, contents))
}

fn pack_folder<W: Write>(
    builder: &mut Builder<W>,
    folder: &Path,
    inside: &Path,
    contents: &mut Contents,
) -> io::Result<()> {
    let mut entries = fs::read_dir(folder)?.collect::<io::Result<Vec<_>>>()?;
    entries.sort_by_key(fs::DirEntry::file_name);
    for entry in entries {
        // It describes a link itself, and not what the link leads to.
        let about = entry.metadata()?;
        let name = inside.join(entry.file_name());
        let mut header = Header::new_gnu();
        header.set_mode(mode(&about));
        let changed = since_1970(about.modified()?);
        header.set_mtime(rounded(changed));
        // The header holds only seconds, and some launchers compare the times of two files.
        let exact = format!("{}.{:09}", changed.as_secs(), changed.subsec_nanos());
        builder.append_pax_extensions([("mtime", exact.as_bytes())])?;
        contents.entries += 1;
        if about.is_dir() {
            header.set_entry_type(EntryType::Directory);
            header.set_size(0);
            builder.append_data(&mut header, &name, io::empty())?;
            pack_folder(builder, &entry.path(), &name, contents)?;
        } else if about.is_file() {
            header.set_entry_type(EntryType::Regular);
            header.set_size(about.len());
            let mut file = Counted::new(File::open(entry.path())?, about.len());
            builder.append_data(&mut header, &name, &mut file)?;
            file.finish()?;
            contents.bytes += about.len();
        } else {
            return Err(io::Error::other(
                "the login has something in it that is no file",
            ));
        }
    }
    Ok(())
}

/// Reads exactly the length that the header names. A file that changes meanwhile is an error.
struct Counted {
    file: File,
    left: u64,
}

impl Counted {
    fn new(file: File, length: u64) -> Self {
        Self { file, left: length }
    }

    fn finish(mut self) -> io::Result<()> {
        if self.left == 0 && self.file.read(&mut [0])? == 0 {
            Ok(())
        } else {
            Err(io::Error::other("the file has changed while it was read"))
        }
    }
}

impl Read for Counted {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let count = (&mut self.file).take(self.left).read(buffer)?;
        self.left -= count as u64;
        Ok(count)
    }
}

/// Writes the contents into `folder`, which is created. Fails with `InvalidData` if the stream is
/// damaged or a path leads out of the folder. What was written before that stays.
pub fn unpack(from: impl Read, folder: &Path) -> io::Result<Contents> {
    read(from, |path, entry| {
        let target = folder.join(path);
        match entry.header().entry_type() {
            EntryType::Directory => fs::create_dir_all(target),
            EntryType::Regular => write_file(&target, entry),
            _ => Ok(()),
        }
    })
}

/// Reads everything to the end without writing it.
pub fn test(from: impl Read) -> io::Result<Contents> {
    read(from, |_, entry| io::copy(entry, &mut io::sink()).map(drop))
}

/// All files with their sizes, and with `/` between the names. Reads everything to the end as well.
pub fn files(from: impl Read) -> io::Result<BTreeMap<String, u64>> {
    let mut files = BTreeMap::new();
    read(from, |path, entry| {
        if entry.header().entry_type() == EntryType::Regular {
            let names: Vec<_> = path.iter().map(|name| name.to_string_lossy()).collect();
            files.insert(names.join("/"), entry.size());
        }
        io::copy(entry, &mut io::sink()).map(drop)
    })?;
    Ok(files)
}

type Entry<'a, R> = tar::Entry<'a, GzDecoder<R>>;

fn read<R: Read>(
    from: R,
    mut each: impl FnMut(&Path, &mut Entry<'_, R>) -> io::Result<()>,
) -> io::Result<Contents> {
    let mut contents = Contents::default();
    let mut archive = Archive::new(GzDecoder::new(from));
    for entry in archive.entries()? {
        let mut entry = entry?;
        let name = entry.path_bytes();
        let name = String::from_utf8_lossy(&name);
        let path = safe_path(&name).ok_or_else(|| {
            let text = format!("unsafe path in account blob: {name}");
            io::Error::new(io::ErrorKind::InvalidData, text)
        })?;
        contents.entries += 1;
        contents.bytes += entry.size();
        each(&path, &mut entry)?;
    }
    // The end of the archive is not the end of the stream, and only there a cut file shows.
    io::copy(&mut archive.into_inner(), &mut io::sink())?;
    Ok(contents)
}

fn write_file<R: Read>(target: &Path, entry: &mut Entry<'_, R>) -> io::Result<()> {
    if let Some(folder) = target.parent() {
        fs::create_dir_all(folder)?;
    }
    let changed = exact_time(entry)?;
    #[cfg(unix)]
    let mode = entry.header().mode()?;
    let mut options = File::options();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, mode & 0o777);
    let mut file = options.open(target)?;
    let written = io::copy(entry, &mut file)?;
    if written != entry.size() {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    file.set_modified(changed)
}

fn exact_time<R: Read>(entry: &mut Entry<'_, R>) -> io::Result<SystemTime> {
    let seconds = entry.header().mtime()?;
    let mut time = Duration::from_secs(seconds);
    for extension in entry.pax_extensions()?.into_iter().flatten() {
        let extension = extension?;
        if extension.key() == Ok("mtime") {
            let exact = extension.value().ok().and_then(parse_time);
            time = exact.ok_or(io::ErrorKind::InvalidData)?;
        }
    }
    SystemTime::UNIX_EPOCH
        .checked_add(time)
        .ok_or_else(|| io::ErrorKind::InvalidData.into())
}

fn parse_time(text: &str) -> Option<Duration> {
    let (seconds, nanos) = text.split_once('.')?;
    (nanos.len() == 9).then_some(())?;
    Some(Duration::new(seconds.parse().ok()?, nanos.parse().ok()?))
}

fn since_1970(time: SystemTime) -> Duration {
    time.duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
}

fn rounded(time: Duration) -> u64 {
    time.as_secs() + u64::from(time.subsec_nanos() >= 500_000_000)
}

#[cfg(unix)]
fn mode(about: &fs::Metadata) -> u32 {
    std::os::unix::fs::PermissionsExt::mode(&about.permissions()) & 0o777
}

/// The numbers that Go makes up on Windows.
#[cfg(not(unix))]
fn mode(about: &fs::Metadata) -> u32 {
    match (about.is_dir(), about.permissions().readonly()) {
        (true, _) => 0o777,
        (false, true) => 0o444,
        (false, false) => 0o666,
    }
}

/// The path below the folder, without `.` and `..`. Nothing if it leads out of the folder, or is
/// the folder itself.
fn safe_path(name: &str) -> Option<PathBuf> {
    let mut path = PathBuf::new();
    for component in Path::new(name).components() {
        match component {
            Component::Normal(part) if cfg!(windows) && part.to_string_lossy().contains(':') => {
                return None;
            }
            Component::Normal(part) => path.push(part),
            Component::CurDir => {}
            Component::ParentDir => {
                if !path.pop() {
                    return None;
                }
            }
            // Without a drive in front, Go does not see an absolute path here on Windows.
            Component::RootDir if cfg!(windows) => {}
            Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    (path != Path::new("")).then_some(path)
}
