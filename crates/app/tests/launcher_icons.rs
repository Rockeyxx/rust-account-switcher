//! Every launcher has an icon file, and every icon file is readable and visible.

use std::{collections::BTreeSet, fs, path::PathBuf};

use i_slint_core::graphics::{Image, IntSize, image_to_rgba8_with_target_size};
use raswitcher_core::{
    launcher::KEYS,
    recipe::catalog::{CATALOG, icon},
};

/// Cargo starts the tests in the folder of the package, also in the sandbox, where the full path is
/// another one.
fn icons() -> PathBuf {
    "assets/launchers".into()
}

#[test]
fn every_launcher_has_one_icon_and_no_icon_is_left_over() {
    let wanted: BTreeSet<String> = KEYS
        .iter()
        .copied()
        .chain(CATALOG.names())
        .map(icon)
        .collect();
    assert_eq!(wanted.len(), 29);
    let expected: BTreeSet<String> = wanted.iter().map(|name| format!("{name}.svg")).collect();
    let present: BTreeSet<String> = fs::read_dir(icons())
        .expect("the icons folder can be read")
        .map(|entry| {
            entry
                .expect("an icon entry can be read")
                .file_name()
                .to_str()
                .expect("an icon name is UTF-8")
                .to_owned()
        })
        .collect();
    assert_eq!(present, expected);
}

#[test]
fn every_icon_is_an_svg_and_is_not_empty_at_32_by_32() {
    for entry in fs::read_dir(icons()).expect("the icons folder can be read") {
        let path = entry.expect("an icon entry can be read").path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let bytes = fs::read(&path).unwrap_or_else(|error| panic!("{name}: {error}"));
        let image =
            Image::load_from_svg_data(&bytes).unwrap_or_else(|_| panic!("{name} is not an SVG"));
        let pixels = image_to_rgba8_with_target_size(&image, IntSize::new(32, 32))
            .unwrap_or_else(|| panic!("{name} cannot be drawn at 32 by 32"));
        assert_eq!(pixels.size(), IntSize::new(32, 32), "{name}");
        assert!(
            pixels.as_slice().iter().any(|pixel| pixel.a != 0),
            "{name} is empty at 32 by 32"
        );
    }
}
