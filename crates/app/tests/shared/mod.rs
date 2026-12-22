//! The app with the made-up launcher of the tests of `core`.

#[allow(dead_code)]
#[path = "../../../core/tests/switch/made_up.rs"]
pub mod made_up;

use std::{path::PathBuf, sync::Arc};

use made_up::{MadeUp, Scene, Style};
use raswitcher::real::Real;
use raswitcher_core::{jobs::Jobs, launcher::Launcher, os::System, vault::Vault};

/// Nothing is special about this launcher.
pub const PLAIN: Style = Style {
    own_ids: false,
    like_steam: false,
    like_xbox: false,
    closes_before_save: false,
    not_remembered: false,
    names_halves: false,
};

pub fn real(scene: &Arc<Scene>) -> Real {
    let launcher = scene.clone();
    let make = move |system: &Arc<dyn System>, jobs: &Jobs, _: &_| {
        let vault = Vault::new(jobs.folder().join("Vault"), system.clone());
        let scene = launcher.clone();
        vec![Box::new(MadeUp { scene, vault }) as Box<dyn Launcher>]
    };
    let program = PathBuf::from("raswitcher.exe");
    Real::new(scene.pc.clone(), Box::new(make), program).unwrap()
}
