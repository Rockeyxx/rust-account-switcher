//! Made-up accounts for `--demo`, with drawn pictures.

use crate::{
    pictures::Picture,
    views::{Account, Content, Kind, Launcher, Moment},
};

macro_rules! drawn {
    ($name:literal) => {
        Picture::Drawn(include_str!(concat!("../assets/demo/", $name, ".svg")))
    };
}
macro_rules! logo {
    ($name:literal) => {
        include_bytes!(concat!("../assets/launchers/", $name, ".svg")).as_slice()
    };
}

const BEAR: Picture = drawn!("bear");
const JELLYFISH: Picture = drawn!("jellyfish");
const NIGHT: Picture = drawn!("night");
const TIGER: Picture = drawn!("tiger");
const CAR: Picture = drawn!("car");
const WALRUS: Picture = drawn!("walrus");
const CAMERA: Picture = drawn!("camera");
const COYOTE: Picture = drawn!("coyote");
const BULLDOG: Picture = drawn!("bulldog");
const MACAQUE: Picture = drawn!("macaque");
const VULTURE: Picture = drawn!("vulture");
const BLANKET: Picture = drawn!("blanket");
const PUG: Picture = drawn!("pug");
const LIONESS: Picture = drawn!("lioness");

/// The 30 accounts of the demo. The first ones of every launcher are those of the mockup.
pub fn accounts() -> Content {
    let mut content = mockup();
    let steam = &mut content.launchers[0];
    for (name, login, picture, days) in [
        ("Lioness", "lioness_7", Some(LIONESS), Some(205)),
        ("Bulldog", "sunday_bulldog", Some(BULLDOG), Some(190)),
        ("دب رمادي", "gray_bear", Some(BEAR), Some(177)),
        ("灰熊", "huixiong", None, Some(171)),
        ("🐻 Bear cub", "bear_cub", Some(BEAR), Some(160)),
        ("グリズリー", "grizzly_jp", None, Some(155)),
        (
            "The account with the longest name",
            "one_very_long_login_name_1984",
            None,
            Some(140),
        ),
        ("Гризли", "grizli", None, Some(133)),
        ("Vulture", "vulture_9", Some(VULTURE), Some(119)),
        ("Macaque", "macaque_eu", Some(MACAQUE), Some(101)),
        ("Sunday Pug", "sunday_pug", Some(PUG), Some(74)),
        ("Coyote", "coyote_x", Some(COYOTE), Some(61)),
        ("Quiet one", "quiet_one", None, None),
    ] {
        let id = format!("s{}", steam.accounts.len());
        let ends = days.map(|days| Moment::now().plus_days(days));
        steam.accounts.push(Account {
            picture,
            ends,
            ..account(&id, name, login, None)
        });
    }
    content
}

/// Exactly the accounts of the mockup, to compare the two.
pub fn mockup() -> Content {
    let now = Moment::now();
    let mail = "grizzly@example.com";
    let steam = [
        ("grizzly", "Grizzly", "grizzly_main", BEAR, 0, 198),
        ("jelly", "Jellyfish", "jelly_fish7", JELLYFISH, 1, 164),
        ("night", "Nightrun", "nightrun22", NIGHT, 21, 121),
        ("tiger", "tiger.exe", "tiger_exe", TIGER, 30, 88),
        ("garage", "Buick58", "garage_trades", CAR, 150, 40),
        ("lan", "Walrus", "lanspare", WALRUS, 180, 12),
        ("old", "Old account", "zx_2014", CAMERA, 240, 0),
    ]
    .map(|(id, name, login, picture, used, days)| Account {
        picture: Some(picture),
        ends: Some(now.plus_days(days)),
        ..account(id, name, login, Some(used))
    });
    let others = |accounts: &[(&str, &str, &str, Picture, i64)]| {
        let one = |&(id, name, login, picture, used): &_| Account {
            picture: Some(picture),
            ..account(id, name, login, Some(used))
        };
        accounts.iter().map(one).collect::<Vec<_>>()
    };
    let mut launchers = vec![
        launcher("steam", "Steam", Kind::Steam, logo!("steam"), steam.into()),
        launcher(
            "epic",
            "Epic Games",
            Kind::Recipe,
            logo!("epic-games"),
            others(&[
                ("e1", "Coyote", "coyote_eg", COYOTE, 0),
                ("e2", "Bulldog", "sunday_bulldog", BULLDOG, 14),
                ("e3", "Grizzly", "grizzly_main", BEAR, 30),
            ]),
        ),
        launcher(
            "riot",
            "Riot Games",
            Kind::Recipe,
            logo!("riot-games"),
            others(&[
                ("r1", "Macaque", "macaque#EUW", MACAQUE, 1),
                ("r2", "Vulture", "vulture#EUW", VULTURE, 4),
                ("r3", "Duo account", "pugduo#EUNE", BLANKET, 30),
            ]),
        ),
        launcher(
            "xbox",
            "Xbox",
            Kind::Xbox,
            logo!("xbox"),
            others(&[
                ("x1", "Grizzly", mail, BEAR, 0),
                ("x2", "Pug", "sunday.pug@example.com", PUG, 7),
            ]),
        ),
        launcher(
            "store",
            "Microsoft Store",
            Kind::Store,
            logo!("microsoft-store"),
            others(&[
                ("m1", "Grizzly", mail, BEAR, 3),
                ("m2", "home@example.com", "home@example.com", BLANKET, 3),
            ]),
        ),
    ];
    launchers[0].accounts[4].label = Some("Garage sale".into());
    launchers[0].accounts[5].label = Some("LAN spare".into());
    launchers[4].accounts[1].label = Some("Family Game Pass".into());
    Content {
        launchers,
        update: Some("1.1".into()),
    }
}

fn launcher(
    id: &str,
    name: &str,
    kind: Kind,
    icon: &'static [u8],
    accounts: Vec<Account>,
) -> Launcher {
    let signed_in = accounts.first().map(|account| account.id.clone());
    Launcher {
        id: id.into(),
        name: name.into(),
        kind,
        icon,
        accounts,
        signed_in,
    }
}

fn account(id: &str, name: &str, login: &str, used_days_ago: Option<i64>) -> Account {
    Account {
        id: id.into(),
        name: name.into(),
        login: login.into(),
        label: None,
        picture: None,
        own_picture: None,
        last_used: used_days_ago.map(|days| Moment::now().plus_days(-days)),
        ends: None,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_demo_has_30_accounts() {
        let accounts: Vec<_> = super::accounts()
            .launchers
            .into_iter()
            .flat_map(|l| l.accounts)
            .collect();
        assert_eq!(accounts.len(), 30);
    }
}
