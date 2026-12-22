use std::fs;

use raswitcher_core::error::Result;
use raswitcher_core::lnk::{Shortcut, ansi_at, decode_ansi, parse, read, target_in, unicode_at};
use serde_json::{Value, json};

use super::Answer;

pub fn call(function: &str, args: &[Value]) -> Option<Answer> {
    let data = bytes(args.first()?.as_str()?);
    let number = |index: usize| usize::try_from(args.get(index)?.as_u64()?).ok();
    let result = match (function, args.len()) {
        ("PortParseLnk", 1) => return Some(without_folder(parse(&data))),
        ("PortParseLnkDetails", 1) => {
            let all = |s: Shortcut| json!([s.target, s.arguments, s.folder, s.icon]);
            return Some(parse(&data).map(all).map_err(|error| error.to_string()));
        }
        ("PortReadLnkShortcut", 1) => {
            let folder = tempfile::tempdir().unwrap();
            let file = folder.path().join("launcher.lnk");
            fs::write(&file, data).unwrap();
            return Some(without_folder(read(&file)));
        }
        ("PortPathFromLinkInfo", 1) => json!(target_in(&data)),
        ("PortDecodeANSIString", 1) => json!(decode_ansi(&data)),
        ("PortReadAnsiSZ", 3) => json!(ansi_at(&data[..number(2)?], number(1)?)),
        ("PortReadUTF16Z", 3) => json!(unicode_at(&data[..number(2)?], number(1)?)),
        _ => return None,
    };
    Some(Ok(result))
}

fn without_folder(shortcut: Result<Shortcut>) -> Answer {
    let parts = |s: Shortcut| json!([s.target, s.arguments, s.icon]);
    shortcut.map(parts).map_err(|error| error.to_string())
}

/// Reads hexadecimal numbers.
pub fn bytes(digits: &str) -> Vec<u8> {
    let (pairs, _) = digits.as_bytes().as_chunks::<2>();
    let byte = |pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap();
    pairs.iter().map(|pair| byte(pair.as_slice())).collect()
}
