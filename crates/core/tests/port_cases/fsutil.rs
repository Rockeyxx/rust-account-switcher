use std::io;

use raswitcher_core::error::{Cause, Error};
use raswitcher_core::fsutil::{
    copy_file, copy_file_into, copy_folder, find, has_pattern, is_link, is_temporary,
    pattern_folder, read, remove, retry, saved_pattern_folder, write,
};
use serde_json::{Value, json};

use super::Answer;
use super::folder::{TestFolder, cause};

pub fn call(function: &str, args: &[Value]) -> Option<Answer> {
    let text = |index: usize| args.get(index)?.as_str();
    let files = || TestFolder::read(args.first()?);
    let number = || {
        Some(io::Error::from_raw_os_error(
            args.first()?.as_i64()?.try_into().ok()?,
        ))
    };
    let result = match (function, args.len()) {
        ("PortHasGlobPattern", 1) => json!(has_pattern(text(0)?)),
        ("PortGlobPatternBaseDir", 1) => json!(pattern_folder(text(0)?)),
        ("PortGlobDestinationRoot", 2) => json!(saved_pattern_folder(text(0)?, text(1)?)),
        ("PortIsRetriableRenameErr", 1) => json!(is_temporary(&number()?)),
        // TcNo looks for words in the text of the error.
        ("PortIsSharingViolationErr", 1) => json!(Cause::of(&number()?) == Cause::Locked),
        ("PortRenameWithRetry" | "PortReadWithRetry", 1) => fail_with(&args[0])?,
        ("PortWriteFileAtomic" | "PortWriteFileAtomicDurable", 3) => {
            let files = files()?;
            let result = write(&files.path(text(1)?), text(2)?.as_bytes());
            json!([files.all(), cause(&result)])
        }
        ("PortReadFileWithRetry", 2) => {
            let result = read(&files()?.path(text(1)?));
            let cause = cause(&result);
            json!([
                String::from_utf8(result.unwrap_or_default()).unwrap(),
                cause
            ])
        }
        ("PortRemoveAllWithRetry", 2) => {
            let files = files()?;
            let result = remove(&files.path(text(1)?));
            json!([files.all(), cause(&result)])
        }
        ("PortCopyFile" | "PortCopyFileToDir" | "PortCopyDir", 3) => {
            let copy = match function {
                "PortCopyFile" => copy_file,
                "PortCopyFileToDir" => copy_file_into,
                _ => copy_folder,
            };
            let files = files()?;
            let result = copy(&files.path(text(1)?), &files.path(text(2)?));
            json!([files.all(), cause(&result)])
        }
        ("PortIsReparsePoint", 2) => {
            let result = is_link(&files()?.path(text(1)?));
            let cause = cause(&result);
            json!([result.unwrap_or_default(), cause])
        }
        ("PortGlob", 2) => {
            let files = files()?;
            let found = find(&files.text_path(text(1)?));
            let valid = found.is_ok();
            let found = found.unwrap_or_default();
            json!([
                found
                    .iter()
                    .map(|path| files.inside(path))
                    .collect::<Vec<_>>(),
                valid
            ])
        }
        _ => return None,
    };
    Some(Ok(result))
}

/// Fails once with each of these numbers and then succeeds.
fn fail_with(failures: &Value) -> Option<Value> {
    let failures: Option<Vec<i32>> = serde_json::from_value(failures.clone()).ok()?;
    let failures = failures.unwrap_or_default();
    let mut attempts = 0;
    let result = retry(|| {
        attempts += 1;
        match failures.get(attempts - 1) {
            Some(number) => Err(io::Error::from_raw_os_error(*number)),
            None => Ok(()),
        }
    });
    Some(json!([
        attempts,
        cause(&result.map_err(Error::system(|| "try")))
    ]))
}
