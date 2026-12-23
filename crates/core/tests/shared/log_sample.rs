//! The samples of the log for the script of the final tests, `installer/test.ps1`.

use std::fs;
use std::path::Path;

/// Compares the log of a made-up PC with `sample`, the content of `installer/test-logs/<name>`.
/// With `RASWITCHER_WRITE_SAMPLES` it writes that file anew.
pub fn compare(app_folder: &Path, name: &str, sample: &str) {
    let log = fs::read_to_string(app_folder.join("Logs").join("raswitcher.log")).unwrap();
    if std::env::var_os("RASWITCHER_WRITE_SAMPLES").is_some() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../installer/test-logs");
        fs::write(folder.join(name), &log).unwrap();
        return;
    }
    assert_eq!(
        log, sample,
        "installer/test.ps1 reads these lines. Write the new sample with RASWITCHER_WRITE_SAMPLES=1, \
         and then run installer/test.Tests.ps1"
    );
}
