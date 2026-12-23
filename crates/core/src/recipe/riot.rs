//! Asks the running Riot Client for the number of the profile picture. It stands in none of the
//! client's files.

use std::path::Path;
use std::time::Duration;

use super::Installed;
use super::select::{json_text, json_value};
use super::transforms::Pipeline;
use crate::error::{Error, Result};
use crate::fsutil;

/// `RIOT_CLIENT_API::<lockfile>::<address>::<JSON path>`
const RIOT_CLIENT_API: &str = "RIOT_CLIENT_API::";

const USER: &str = "riot";
const ANSWERS_IN: Duration = Duration::from_secs(4);

/// What the client writes into a file while it runs: `<name>:<program>:<port>:<password>:https`.
#[derive(Debug, PartialEq, Eq)]
pub struct Lockfile<'a> {
    pub port: u16,
    pub password: &'a str,
}

impl<'a> Lockfile<'a> {
    pub fn parse(text: &'a str) -> Result<Self> {
        let wrong = |what: String| Err(Error::unexpected(format!("riot lockfile: {what}")));
        let parts: Vec<_> = text.trim().split(':').map(str::trim).collect();
        let [_, _, port, password, protocol, ..] = parts[..] else {
            return wrong(format!("expected 5 fields, got {}", parts.len()));
        };
        let port = match port.parse() {
            Ok(port) if port > 0 => port,
            _ => return wrong("invalid port".into()),
        };
        if password.is_empty() {
            return wrong("empty password".into());
        }
        let protocol = protocol.to_lowercase();
        if protocol != "https" {
            return wrong(format!("unsupported protocol {protocol:?}"));
        }
        Ok(Self { port, password })
    }
}

pub fn is_riot_call(text: &str) -> bool {
    text.trim().starts_with(RIOT_CLIENT_API)
}

impl Installed<'_> {
    /// The value that the text of a recipe names. Fails if the client does not run, or if another
    /// account than `id` is signed in to it. An empty ID fits every account.
    pub fn riot_value(&self, text: &str, id: &str) -> Result<String> {
        let wrong = || Error::unexpected("invalid RIOT_CLIENT_API reference");
        let pipeline = Pipeline::parse(text.trim());
        let call = pipeline.text.strip_prefix(RIOT_CLIENT_API);
        let mut parts = call.ok_or_else(wrong)?.splitn(3, "::").map(str::trim);
        let (Some(lockfile), Some(address), Some(path)) =
            (parts.next(), parts.next(), parts.next())
        else {
            return Err(wrong());
        };
        let lockfile = self.expand(lockfile);
        if lockfile.is_empty() || address.is_empty() || path.is_empty() {
            return Err(wrong());
        }
        let address = format!("/{}", address.trim_start_matches('/'));
        let value = self.ask_riot_client(Path::new(&lockfile), &address, path, id.trim())?;
        let pipeline = Pipeline {
            text: &value,
            ..pipeline
        };
        Ok(pipeline.run().trim().to_owned())
    }

    fn ask_riot_client(
        &self,
        lockfile: &Path,
        address: &str,
        path: &str,
        id: &str,
    ) -> Result<String> {
        let wrong = |what: &str| {
            let problem = format!("riot client api {address}: {what}");
            Error::unexpected(problem)
        };
        let lockfile = fsutil::read(lockfile)?;
        let lockfile = String::from_utf8_lossy(&lockfile);
        let Lockfile { port, password } = Lockfile::parse(&lockfile)?;
        let answer = self
            .system
            .get_local(port, address, USER, password, ANSWERS_IN)?;
        let answer = String::from_utf8_lossy(&answer);
        if !gjson::valid(&answer) {
            return Err(wrong("invalid JSON"));
        }
        let text = |path| json_value(&answer, path).map(|value| json_text(&value));
        let signed_in = text("puuid").unwrap_or_default();
        if !id.is_empty() && !signed_in.trim().eq_ignore_ascii_case(id) {
            return Err(wrong("signed in as a different account"));
        }
        let is_single = |value: &gjson::Value| {
            use gjson::Kind::{Array, Null, Object};
            !matches!(value.kind(), Array | Null | Object)
        };
        if !json_value(&answer, path).is_some_and(|value| is_single(&value)) {
            return Err(wrong(&format!("{path:?} missing")));
        }
        match text(path).unwrap_or_default().trim() {
            "" => Err(wrong(&format!("{path:?} empty"))),
            value => Ok(value.to_owned()),
        }
    }
}
