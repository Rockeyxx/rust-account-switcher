use std::path::PathBuf;
use std::time::Duration;

use raswitcher_core::os::fake::{Call, Fake};
use raswitcher_core::os::{Clock, Start};
use raswitcher_core::steam::process::{Watch, quit_args};
use serde_json::{Value, json};

use super::Answer;

pub fn call(function: &str, args: &[Value]) -> Option<Answer> {
    match (function, args) {
        ("PortRelaunchIfSteamVanishes", [found, fails, watch, poll]) => {
            Some(Ok(watched(found, fails, watch, poll)?))
        }
        ("PortDescriptorQuitArgs", []) => Some(Ok(json!(quit_args()))),
        _ => None,
    }
}

/// Whether Steam was started again, how often, after how many looks the watch has ended, and
/// whether the start has failed.
fn watched(found: &Value, fails: &Value, watch: &Value, poll: &Value) -> Option<Value> {
    let folder = tempfile::tempdir().ok()?;
    let program: PathBuf = folder.path().join("steam.exe");
    std::fs::write(&program, "").ok()?;
    let fake = Fake::new(folder.path());
    if fails.as_bool()? {
        fake.fail(Call::Start, 1, 5);
    }
    let start = Start {
        program,
        args: vec![],
        hidden: false,
    };
    let until = fake.now() + Duration::from_millis(watch.as_u64()?);
    let mut watch = Watch::new(start, until);
    let (mut looks, mut failed) = (0, false);
    loop {
        fake.sleep(Duration::from_millis(poll.as_u64()?));
        if watch.is_over(fake.now()) {
            break;
        }
        let runs = found.get(looks).is_none_or(|runs| runs == true);
        looks += 1;
        failed |= watch.look(&fake, runs).is_err();
    }
    let starts = fake.started().len() + usize::from(failed);
    Some(json!([starts > 0, starts, looks, failed]))
}
