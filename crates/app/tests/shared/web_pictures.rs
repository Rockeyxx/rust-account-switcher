//! Accounts whose picture is on the internet.

use raswitcher_core::{
    jobs::Jobs,
    launcher::{Known, Picture},
};

use crate::shared::made_up::Scene;

/// The login of this account was saved, and its picture is on the internet.
pub fn save_with_picture(scene: &Scene, launcher: &str, user: &str) -> String {
    let url = format!("https://raw.communitydragon.org/{user}.png");
    let known = Known {
        id: user.into(),
        picture: Some(Picture::Url(url.clone())),
        ..Known::default()
    };
    let jobs = Jobs::new(scene.app(), scene.pc.clone());
    let saved = jobs.accounts.change(|accounts| {
        let file = format!("{user}1");
        accounts.login_saved(launcher, &known, &file);
    });
    saved.unwrap();
    url
}

pub fn png(color: [u8; 4]) -> Vec<u8> {
    let mut file = std::io::Cursor::new(vec![]);
    image::RgbaImage::from_pixel(40, 30, image::Rgba(color))
        .write_to(&mut file, image::ImageFormat::Png)
        .unwrap();
    file.into_inner()
}
