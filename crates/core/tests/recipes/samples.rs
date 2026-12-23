//! What the logins of the 27 launchers look like, with made-up contents.
//!
//! In a place and in a text, `{user}` is the name of an account, `{mail}` its mail address, `{id}` a
//! long ID, `{n}` the number of the login, and `{jwt}` a token with the ID. In `login`, an empty text
//! stands for a token that is different in every file.

/// One launcher.
pub struct Sample {
    pub key: &'static str,
    /// The program that the user starts, below the folder with the games.
    pub program: &'static str,
    /// Every file, registry value and credential of a login. The first one is the newest.
    pub login: &'static [(&'static str, &'static str)],
    /// Files that stand beside the login and belong to nobody.
    pub others: &'static [&'static str],
    /// What is different after the login was away and has come back. Nothing means that it is gone.
    pub comes_back_as: &'static [(&'static str, Option<&'static str>)],
    /// What the launcher does when the user signs out in it.
    pub signs_out: &'static [(&'static str, Option<&'static str>)],
    /// The service of the launcher: its name and its program.
    pub service: Option<(&'static str, &'static str)>,
}

const NONE: Sample = Sample {
    key: "",
    program: "",
    login: &[],
    others: &[],
    comes_back_as: &[],
    signs_out: &[],
    service: None,
};

/// Discord and its two test versions differ only in the names.
macro_rules! discord {
    ($key:literal, $folder:literal, $data:literal, $page:literal) => {
        Sample {
            key: $key,
            program: concat!($folder, r"\Update.exe"),
            login: &[
                (
                    concat!(r"LEVELDB:%AppData%\", $data, r"\Local Storage\leveldb"),
                    concat!(
                        "_https://",
                        $page,
                        "\0\u{1}MultiAccountStore=\u{1}",
                        r#"{"_state":{"users":[{"id":"{id}","username":"{user}","avatar":"{user}-{n}","tokenStatus":{n}}]}}"#
                    ),
                ),
                (
                    concat!(r"%AppData%\", $data, r"\blob_storage\{id}\1"),
                    "",
                ),
                (concat!(r"%AppData%\", $data, r"\Cache\index"), ""),
                (concat!(r"%AppData%\", $data, r"\Cache\data_0"), ""),
                (concat!(r"%AppData%\", $data, r"\Cache\data_{user}"), ""),
                (
                    concat!(
                        r"%AppData%\",
                        $data,
                        r"\Code Cache\js\index-dir\the-real-index"
                    ),
                    "",
                ),
                (concat!(r"%AppData%\", $data, r"\GPUCache\data_1"), ""),
                (concat!(r"%AppData%\", $data, r"\Network\Cookies"), ""),
                (concat!(r"%AppData%\", $data, r"\sentry\scope_v3.json"), ""),
                (
                    concat!(r"%AppData%\", $data, r"\Session Storage\00000{n}.log"),
                    "",
                ),
                (concat!(r"%AppData%\", $data, r"\settings.json"), ""),
                (concat!(r"%AppData%\", $data, r"\Preferences"), ""),
            ],
            others: &[
                concat!(r"%AppData%\", $data, r"\Cache\f_000001"),
                concat!(r"%AppData%\", $data, r"\Local Storage\other"),
                concat!(r"%AppData%\", $data, r"\Local State"),
            ],
            signs_out: &[(
                concat!(r"LEVELDB:%AppData%\", $data, r"\Local Storage\leveldb"),
                Some(concat!(
                    "_https://",
                    $page,
                    "\0\u{1}MultiAccountStore=\u{1}",
                    r#"{"_state":{"users":[]}}"#
                )),
            )],
            ..NONE
        }
    };
}

pub static SAMPLES: [Sample; 27] = [
    Sample {
        key: "Albion Online",
        program: r"AlbionOnline\launcher\AlbionLauncher.exe",
        login: &[
            (
                r"REG:HKCU\Software\Sandbox Interactive GmbH\Albion Online Client:LastUsedAccountId_h136571812",
                "hex:{id}",
            ),
            (
                r"REG:HKCU\Software\Sandbox Interactive GmbH\Albion Online Client:login.last_h1502067074",
                "hex:{mail}",
            ),
            (
                r"REG:HKCU\Software\Sandbox Interactive GmbH\Albion Online Client:login.hash_h1501923354",
                "hex:{user} {n}",
            ),
        ],
        others: &[
            r"REG:HKCU\Software\Sandbox Interactive GmbH\Albion Online Client:Screenmanager_h1",
        ],
        signs_out: &[
            (
                r"REG:HKCU\Software\Sandbox Interactive GmbH\Albion Online Client:LastUsedAccountId_h136571812",
                None,
            ),
            (
                r"REG:HKCU\Software\Sandbox Interactive GmbH\Albion Online Client:login.hash_h1501923354",
                None,
            ),
            (
                r"REG:HKCU\Software\Sandbox Interactive GmbH\Albion Online Client:login.last_h1502067074",
                None,
            ),
        ],
        ..NONE
    },
    Sample {
        key: "Arena Breakout: Infinite",
        program: r"Arena Breakout Infinite\arena_breakout_infinite_launcher.exe",
        login: &[
            (
                r"%AppData%\arena_breakout_infinite_launcher\30061\service\intl_auth.txt",
                "",
            ),
            (
                r"%AppData%\arena_breakout_infinite_launcher_Steam\29158\service\intl_auth.txt",
                "older {user} {n}",
            ),
            (r"%Platform_Folder%\launcher\Cache\TSF4G2\session", ""),
            (r"%Platform_Folder%\launcher\Cache\TSF4G2\{user}\key", ""),
        ],
        others: &[
            r"%Platform_Folder%\launcher\Cache\other",
            r"%AppData%\arena_breakout_infinite_launcher\30061\service\log.txt",
        ],
        // The recipe saves both files as one, and the newer one counts.
        comes_back_as: &[(
            r"%AppData%\arena_breakout_infinite_launcher_Steam\29158\service\intl_auth.txt",
            Some(r"=%AppData%\arena_breakout_infinite_launcher\30061\service\intl_auth.txt"),
        )],
        signs_out: &[
            (
                r"%AppData%\arena_breakout_infinite_launcher\30061\service\intl_auth.txt",
                None,
            ),
            (
                r"%AppData%\arena_breakout_infinite_launcher_Steam\29158\service\intl_auth.txt",
                None,
            ),
        ],
        ..NONE
    },
    Sample {
        key: "BattleNet",
        program: r"Battle.net\Battle.net.exe",
        login: &[
            (
                r"%AppData%\Battle.net\Battle.net.config",
                r#"{"Client":{"Sound":"on","SavedAccountNames":"{mail},second-{mail}"},"Games":{"a":1}}"#,
            ),
            (
                r"%LocalAppData%\Battle.net\BrowserCaches\common\Network\Cookies",
                "",
            ),
            (
                r"%LocalAppData%\Battle.net\BrowserCaches\common\Network\Cookies-journal",
                "",
            ),
        ],
        others: &[r"%LocalAppData%\Battle.net\BrowserCaches\common\Network\Trust Tokens"],
        comes_back_as: &[
            (
                r"%AppData%\Battle.net\Battle.net.config",
                // The file has other settings too, so it keeps the time of the last change.
                Some(
                    r#"any time:{"Client":{"Sound":"on","SavedAccountNames":"{mail}"},"Games":{"a":1}}"#,
                ),
            ),
            (
                // Only a new sign-in clears the browser of the launcher. A switch leaves it alone.
                r"%LocalAppData%\Battle.net\BrowserCaches\common\Network\Cookies",
                Some("anything"),
            ),
            (
                r"%LocalAppData%\Battle.net\BrowserCaches\common\Network\Cookies-journal",
                Some("anything"),
            ),
        ],
        signs_out: &[(
            r"%AppData%\Battle.net\Battle.net.config",
            Some(r#"{"Client":{"Sound":"on","SavedAccountNames":""},"Games":{"a":1}}"#),
        )],
        ..NONE
    },
    Sample {
        key: "Delta Force",
        program: r"Delta Force\df_launcher_global.exe",
        login: &[
            (
                r"%AppData%\df_launcher_global_30029601_Steam\29158\service\intl_auth.txt",
                "",
            ),
            (
                r"%AppData%\df_launcher_global_30029601\29158\service\intl_auth.txt",
                "older {user} {n}",
            ),
            (r"%Platform_Folder%\launcher\Cache\TSF4G2\session", ""),
        ],
        others: &[r"%AppData%\df_launcher_global_30029601\29158\service\log.txt"],
        comes_back_as: &[(
            r"%AppData%\df_launcher_global_30029601\29158\service\intl_auth.txt",
            Some(r"=%AppData%\df_launcher_global_30029601_Steam\29158\service\intl_auth.txt"),
        )],
        signs_out: &[
            (
                r"%AppData%\df_launcher_global_30029601_Steam\29158\service\intl_auth.txt",
                None,
            ),
            (
                r"%AppData%\df_launcher_global_30029601\29158\service\intl_auth.txt",
                None,
            ),
        ],
        ..NONE
    },
    discord!("Discord", "Discord", "discord", "discord.com"),
    discord!(
        "Discord Canary",
        "DiscordCanary",
        "discordcanary",
        "canary.discord.com"
    ),
    discord!("Discord PTB", "DiscordPTB", "discordptb", "ptb.discord.com"),
    Sample {
        key: "EA Desktop",
        program: r"Electronic Arts\EA Desktop\EA Desktop\EADesktop.exe",
        login: &[
            (
                r"%LocalAppData%\Electronic Arts\EA Desktop\cookie.ini",
                "[General]\nremid={user} {n}\n",
            ),
            (
                r"%LocalAppData%\Electronic Arts\EA Desktop\telemetry.ini",
                "[General]\nuser.id={id}\n",
            ),
            (
                r"%LocalAppData%\Electronic Arts\EA Desktop\user_{id}.ini",
                "",
            ),
            (r"%ProgramData%\EA Desktop\530c11479fe252fc\IS", ""),
        ],
        others: &[r"%LocalAppData%\Electronic Arts\other"],
        signs_out: &[(
            r"%LocalAppData%\Electronic Arts\EA Desktop\cookie.ini",
            Some(""),
        )],
        service: Some(("EABackgroundService", "EABackgroundService.exe")),
        ..NONE
    },
    Sample {
        key: "Epic Games",
        program: r"Epic Games\Launcher\EpicGamesLauncher.exe",
        login: &[
            (
                r"DPAPI:%LocalAppData%\com.epicgames.eglv2\auth\access-token-prod.dpapi",
                r#"{"account_id":"{id}","token":"{user} {n}"}"#,
            ),
            (
                r"%LocalAppData%\com.epicgames.eglv2\auth\auth.json",
                r#"{"prod":{"account":"{user}","number":{n}}}"#,
            ),
            // The launcher is signed in without it, so half a login could go unnoticed.
            (
                r"DPAPI:%LocalAppData%\com.epicgames.eglv2\auth\refresh-token-prod.dpapi",
                "refresh {user} {n}",
            ),
            (
                "CRED:LegacyGeneric:target=credentials.com.epicgames.eglv2.prod",
                "{user} {n}",
            ),
            (
                r"%LocalAppData%\com.epicgames.eglv2\EBWebView\Default\Cookies",
                "",
            ),
        ],
        others: &[r"%LocalAppData%\com.epicgames.eglv2\settings.json"],
        comes_back_as: &[(
            r"%LocalAppData%\com.epicgames.eglv2\EBWebView\Default\Cookies",
            None,
        )],
        signs_out: &[
            (
                r"%LocalAppData%\com.epicgames.eglv2\auth\access-token-prod.dpapi",
                None,
            ),
            (
                "CRED:LegacyGeneric:target=credentials.com.epicgames.eglv2.prod",
                None,
            ),
        ],
        ..NONE
    },
    Sample {
        key: "Epic Games (Legacy)",
        program: r"Epic Games\Launcher\Portal\Binaries\Win32\EpicGamesLauncher.exe",
        login: &[
            (
                r"%LocalAppData%\EpicGamesLauncher\Saved\Config\WindowsEditor\GameUserSettings.ini",
                "[RememberMe]\nData={user} {n}\n",
            ),
            (
                r"REG:HKCU\Software\Epic Games\Unreal Engine\Identifiers:AccountId",
                "{id}",
            ),
        ],
        others: &[
            r"%LocalAppData%\EpicGamesLauncher\Saved\Config\WindowsEditor\Engine.ini",
            r"REG:HKCU\Software\Epic Games\Unreal Engine\Identifiers:MachineId",
        ],
        signs_out: &[(
            r"REG:HKCU\Software\Epic Games\Unreal Engine\Identifiers:AccountId",
            Some(""),
        )],
        ..NONE
    },
    Sample {
        key: "Escape from Tarkov",
        program: r"BsgLauncher\BsgLauncher.exe",
        login: &[(
            r"%AppData%\Battlestate Games\BsgLauncher\settings",
            r#"{"login":"{mail}","at":"{user} {n}","saveLogin":true}"#,
        )],
        others: &[r"%AppData%\Battlestate Games\BsgLauncher\log.txt"],
        signs_out: &[(
            r"%AppData%\Battlestate Games\BsgLauncher\settings",
            Some(r#"{"login":"","saveLogin":true}"#),
        )],
        ..NONE
    },
    Sample {
        key: "GOG Galaxy",
        program: r"GOG Galaxy\GalaxyClient.exe",
        login: &[
            (
                r"%LocalAppData%\GOG.com\Galaxy\Configuration\config.json",
                "",
            ),
            (r"REG:HKCU\Software\GOG.com\Galaxy\settings:userId", "{id}"),
            (
                r"REG:HKCU\Software\GOG.com\Galaxy\settings:username",
                "{user}",
            ),
            (
                r"REG:HKCU\Software\GOG.com\Galaxy:refreshToken",
                "{user} {n}",
            ),
            (r"%ProgramData%\GOG.com\Galaxy\config.json", ""),
            (r"%ProgramData%\GOG.com\Galaxy\storage\galaxy-2.0.db", ""),
            (
                r"%ProgramData%\GOG.com\Galaxy\storage\galaxy-2.0.db-wal",
                "",
            ),
            (r"%ProgramData%\GOG.com\Galaxy\webcache\common\Cookies", ""),
            (
                r"%ProgramData%\GOG.com\Galaxy\webcache\common\Session Storage\00000{n}.log",
                "",
            ),
            (
                r"%ProgramData%\GOG.com\Galaxy\webcache\common\Local Storage\leveldb\{user}.ldb",
                "",
            ),
        ],
        others: &[
            r"%ProgramData%\GOG.com\Galaxy\webcache\common\Session Storage\CURRENT",
            r"%ProgramData%\GOG.com\Galaxy\storage\plugins.db",
            r"REG:HKCU\Software\GOG.com\Galaxy\settings:language",
        ],
        signs_out: &[
            (r"REG:HKCU\Software\GOG.com\Galaxy\settings:userId", None),
            (r"REG:HKCU\Software\GOG.com\Galaxy:refreshToken", None),
        ],
        service: Some(("GalaxyClientService", "GalaxyClientService.exe")),
        ..NONE
    },
    Sample {
        key: "GeForce Now",
        program: r"NVIDIA Corporation\GeForceNOW\CEF\GeForceNOW.exe",
        login: &[(
            r"%LocalAppData%\NVIDIA Corporation\GeForceNOW\sharedstorage.json",
            "",
        )],
        others: &[r"%LocalAppData%\NVIDIA Corporation\GeForceNOW\console.log"],
        signs_out: &[(
            r"%LocalAppData%\NVIDIA Corporation\GeForceNOW\sharedstorage.json",
            None,
        )],
        ..NONE
    },
    Sample {
        key: "Jagex",
        program: r"Jagex Launcher\JagexLauncher.exe",
        login: &[
            (r"%LocalAppData%\jagex launcher\settings.json", ""),
            (r"%LocalAppData%\jagex launcher\auth\{user}\token", ""),
            (r"%LocalAppData%\jagex launcher\cefcache\Cookies", ""),
            (r"%LocalAppData%\jagex launcher\logs\{n}.log", ""),
            (
                r"%LocalAppData%\Microsoft\Credentials\C5F6B4FF052E05B4F26961945E953169",
                "",
            ),
        ],
        others: &[
            r"%LocalAppData%\Microsoft\Credentials\A0000000000000000000000000000000",
            r"%LocalAppData%\jagex launcher\other",
        ],
        signs_out: &[(
            r"%LocalAppData%\Microsoft\Credentials\C5F6B4FF052E05B4F26961945E953169",
            None,
        )],
        ..NONE
    },
    Sample {
        key: "Magic Arena",
        program: r"MTGA\MTGALauncher\MTGALauncher.exe",
        login: &[
            (
                r"REG:HKCU\SOFTWARE\Wizards Of The Coast\MTGA:LastLoginString_h2517025721",
                "hex:{mail}",
            ),
            (
                r"REG:HKCU\SOFTWARE\Wizards Of The Coast\MTGA:LastLoginDate_h202577560",
                "hex:{user} {n}",
            ),
            (
                r"REG:HKCU\SOFTWARE\Wizards Of The Coast\MTGA:WAS-RefreshToken_h992839947",
                "hex:{user} {n}",
            ),
            (
                r"REG:HKCU\SOFTWARE\Wizards Of The Coast\MTGA:unity.{user}_h1",
                "dword:{n}",
            ),
        ],
        others: &[r"REG:HKCU\SOFTWARE\Wizards Of The Coast\MTGA:Screenmanager_h2"],
        signs_out: &[
            (
                r"REG:HKCU\SOFTWARE\Wizards Of The Coast\MTGA:LastLoginString_h2517025721",
                None,
            ),
            (
                r"REG:HKCU\SOFTWARE\Wizards Of The Coast\MTGA:LastLoginDate_h202577560",
                None,
            ),
            (
                r"REG:HKCU\SOFTWARE\Wizards Of The Coast\MTGA:WAS-RefreshToken_h992839947",
                None,
            ),
            (
                r"REG:HKCU\SOFTWARE\Wizards Of The Coast\MTGA:unity.{user}_h1",
                None,
            ),
        ],
        ..NONE
    },
    Sample {
        key: "Meta Horizon Link",
        program: r"Meta Horizon\Support\oculus-client\Client.exe",
        login: &[
            (r"%AppData%\Oculus\sessions\_oaf\data.sqlite", ""),
            (r"%AppData%\Client\Local Storage\leveldb\{user}.ldb", ""),
            (r"%AppData%\Client\Cookies", ""),
            (r"%AppData%\Client\Cache\data_1", ""),
            (r"%AppData%\Client\blob_storage\{user}\1", ""),
        ],
        others: &[r"%AppData%\Client\Cache\f_00001", r"%AppData%\Oculus\log"],
        signs_out: &[(r"%AppData%\Client\Cookies", None)],
        service: Some(("OVRService", "OVRServiceLauncher.exe")),
        ..NONE
    },
    Sample {
        key: "OBS Studio",
        program: r"obs-studio\bin\64bit\obs64.exe",
        login: &[
            (r"%AppData%\obs-studio\global.ini", ""),
            (r"%AppData%\obs-studio\basic\scenes\{user}.json", ""),
            (r"%AppData%\obs-studio\basic\profiles\Main\basic.ini", ""),
            // The recipe names everything in this folder with a pattern.
            (r"%AppData%\obs-studio\basic\{user}.txt", ""),
        ],
        others: &[r"%AppData%\obs-studio\logs\log.txt"],
        ..NONE
    },
    Sample {
        key: "Oculus",
        program: r"Oculus\Support\oculus-client\OculusClient.exe",
        login: &[
            (r"%AppData%\Oculus\sessions\_oaf\data.sqlite", ""),
            (
                r"%AppData%\OculusClient\Local Storage\leveldb\{user}.ldb",
                "",
            ),
            (r"%AppData%\OculusClient\Cookies", ""),
            (r"%AppData%\OculusClient\GPUCache\index", ""),
        ],
        others: &[r"%AppData%\OculusClient\GPUCache\data_1"],
        signs_out: &[(r"%AppData%\OculusClient\Cookies", None)],
        service: Some(("OVRService", "OVRServiceLauncher.exe")),
        ..NONE
    },
    Sample {
        key: "Origin",
        program: r"Origin\Origin.exe",
        login: &[
            (r"%ProgramData%\Origin\local.xml", ""),
            (r"%AppData%\Origin\local_{id}.xml", ""),
            (r"%AppData%\Origin\ConsolidatedCache\{user}\1", ""),
            (r"%AppData%\Origin\NucleusCache\1", ""),
            (r"%AppData%\Origin\Logs\dserrors.data", ""),
            (r"%ProgramData%\Origin\Subscription\{user}", ""),
            (r"%ProgramData%\Origin\{id}.olc", ""),
        ],
        others: &[r"%ProgramData%\Origin\DownloadCache\1"],
        signs_out: &[(r"%ProgramData%\Origin\local.xml", None)],
        service: Some(("Origin Web Helper Service", "OriginWebHelperService.exe")),
        ..NONE
    },
    Sample {
        key: "PS Remote Play",
        program: r"Sony\PS Remote Play\RemotePlay.exe",
        login: &[(
            r"%LocalAppData%\Sony Corporation\PS Remote Play\setting.cache",
            "",
        )],
        others: &[r"%LocalAppData%\Sony Corporation\PS Remote Play\other"],
        signs_out: &[(
            r"%LocalAppData%\Sony Corporation\PS Remote Play\setting.cache",
            None,
        )],
        ..NONE
    },
    Sample {
        key: "Riot Games",
        program: r"Riot Client\RiotClientServices.exe",
        login: &[
            (
                r"%LocalAppData%\Riot Games\Riot Client\Data\RiotGamesPrivateSettings.yaml",
                "psl:\n  authorization:\n    riot-client:\n      id_token: \"{jwt}\"\n      number: {n}\n",
            ),
            (
                r"%LocalAppData%\Riot Games\Riot Client\Data\Cookies\Cookies",
                "",
            ),
            (
                r"%LocalAppData%\Riot Games\Riot Client\Data\Sessions\{user}",
                "",
            ),
            (
                r"%LocalAppData%\Riot Games\Riot Client\Config\RiotClientSettings.yaml",
                "",
            ),
            // The other file of an older client. Its time tells that it does not count.
            (
                r"%LocalAppData%\Riot Games\Riot Client\Data\RiotClientPrivateSettings.yaml",
                "psl:\n  authorization:\n    riot-client:\n      id_token: \"{jwt of jellyfish}\"\n",
            ),
        ],
        others: &[r"%LocalAppData%\Riot Games\Riot Client\Data\other.yaml"],
        signs_out: &[
            (
                r"%LocalAppData%\Riot Games\Riot Client\Data\RiotGamesPrivateSettings.yaml",
                Some("psl:\n  authorization: {}\n"),
            ),
            (
                r"%LocalAppData%\Riot Games\Riot Client\Data\RiotClientPrivateSettings.yaml",
                None,
            ),
        ],
        ..NONE
    },
    Sample {
        key: "Roblox",
        program: r"Roblox\Versions\RobloxPlayerBeta.exe",
        login: &[
            (
                r"%LocalAppData%\Roblox\LocalStorage\appStorage.json",
                r#"{"UserId":"{id}","Username":"{user}","n":"{n}"}"#,
            ),
            (r"%LocalAppData%\Roblox\LocalStorage\RobloxCookies.dat", ""),
            (
                r"%LocalAppData%\Roblox\UniversalApp\WebView2\EBWebView\Default\Network\Cookies",
                "",
            ),
        ],
        others: &[r"%LocalAppData%\Roblox\LocalStorage\memProfStorage.json"],
        signs_out: &[
            (
                r"%LocalAppData%\Roblox\LocalStorage\appStorage.json",
                Some(r#"{"UserId":"","Username":""}"#),
            ),
            (
                r"%LocalAppData%\Roblox\LocalStorage\RobloxCookies.dat",
                None,
            ),
        ],
        ..NONE
    },
    Sample {
        key: "Rockstar",
        program: r"Rockstar Games\Launcher\LauncherPatcher.exe",
        login: &[
            (
                r"%LocalAppData%\Rockstar Games\Social Club\Launcher\Renderer\Default\Cache\Cache_Data\data_1",
                "\u{1}<Player><Email>{mail}</Email></Player>{n}",
            ),
            (
                r"%LocalAppData%\Rockstar Games\Social Club\Launcher\Renderer\Default\Cache\Cache_Data\data_2",
                "<Email>jellyfish@example.com</Email>",
            ),
            (
                r"%LocalAppData%\Rockstar Games\Launcher\settings_user.dat",
                "",
            ),
            (r"%ProgramData%\Rockstar Games\Launcher\titles.dat", ""),
            (
                r"%Documents%\Rockstar Games\Social Club\Profiles\{id}\profile.dat",
                "",
            ),
            (
                r"%Documents%\Rockstar Games\Social Club\socialclub_launcher.log",
                "",
            ),
        ],
        others: &[r"%Documents%\Rockstar Games\GTA V\settings.xml"],
        signs_out: &[
            (
                r"%LocalAppData%\Rockstar Games\Social Club\Launcher\Renderer\Default\Cache\Cache_Data\data_1",
                Some("empty"),
            ),
            (
                r"%LocalAppData%\Rockstar Games\Social Club\Launcher\Renderer\Default\Cache\Cache_Data\data_2",
                Some("empty"),
            ),
        ],
        service: Some(("Rockstar Service", "RockstarService.exe")),
        ..NONE
    },
    Sample {
        key: "Spotify (Windows Store)",
        program: "",
        login: &[
            (
                r"%LocalAppData%\Packages\SpotifyAB.SpotifyMusic_zpdnekdrzrea0\LocalState\Spotify\prefs",
                "language=\"en\"\nautologin.username=\"{user}\"\nautologin.blob=\"{user} {n}\"\n",
            ),
            (
                r"%LocalAppData%\Packages\SpotifyAB.SpotifyMusic_zpdnekdrzrea0\LocalState\Spotify\offline.bnk",
                "",
            ),
            (
                r"%LocalAppData%\Packages\SpotifyAB.SpotifyMusic_zpdnekdrzrea0\LocalState\Spotify\dbrts\{user}",
                "",
            ),
        ],
        others: &[
            r"%LocalAppData%\Packages\SpotifyAB.SpotifyMusic_zpdnekdrzrea0\LocalState\Spotify\Users\1",
        ],
        signs_out: &[(
            r"%LocalAppData%\Packages\SpotifyAB.SpotifyMusic_zpdnekdrzrea0\LocalState\Spotify\prefs",
            Some("language=\"en\"\n"),
        )],
        ..NONE
    },
    Sample {
        key: "Telegram Desktop",
        program: r"Telegram Desktop\Telegram.exe",
        login: &[
            (r"%Platform_Folder%\tdata\key_datas", ""),
            (r"%Platform_Folder%\tdata\D877F783D5D3EF8Cs", ""),
            (r"%Platform_Folder%\tdata\D877F783D5D3EF8C\maps", ""),
            (r"%Platform_Folder%\tdata\A7FDF864FBC10B7{n}\configs", ""),
        ],
        others: &[
            r"%Platform_Folder%\tdata\settingss",
            r"%Platform_Folder%\tdata\user_data\cache\1",
        ],
        signs_out: &[(r"%Platform_Folder%\tdata\key_datas", None)],
        ..NONE
    },
    Sample {
        key: "Ubisoft",
        program: r"Ubisoft\Ubisoft Game launcher\upc.exe",
        login: &[
            (
                r"%Platform_Folder%\logs\launcher_log.txt",
                "User: 00000000-0000-0000-0000-000000000000\nUser: {id}\n{n}\n",
            ),
            (
                r"%LocalAppData%\Ubisoft Game Launcher\settings.yaml",
                "user:\n  closebehavior: CloseBehavior_Minimize\n  name: {user} {n}\n",
            ),
            (
                r"%LocalAppData%\Ubisoft Game Launcher\ConnectSecureStorage.dat",
                "",
            ),
            (r"%LocalAppData%\Ubisoft Game Launcher\user.dat", ""),
        ],
        others: &[r"%Platform_Folder%\logs\client_log.txt"],
        // The app has the launcher close when its window is closed.
        comes_back_as: &[(
            r"%LocalAppData%\Ubisoft Game Launcher\settings.yaml",
            Some("user:\n  closebehavior: CloseBehavior_Close\n  name: {user} {n}\n"),
        )],
        signs_out: &[
            (
                r"%LocalAppData%\Ubisoft Game Launcher\ConnectSecureStorage.dat",
                None,
            ),
            (r"%LocalAppData%\Ubisoft Game Launcher\user.dat", None),
        ],
        service: Some(("UplayService", "UplayService.exe")),
    },
    Sample {
        key: "WhatsApp (Microsoft Store)",
        program: "",
        login: &[
            (
                r"%LocalAppData%\Packages\5319275A.WhatsAppDesktop_cv1g1gvanyjgm\LocalState\session.db",
                "",
            ),
            (
                r"%LocalAppData%\Packages\5319275A.WhatsAppDesktop_cv1g1gvanyjgm\LocalState\session.db-wal",
                "",
            ),
            (
                r"%LocalAppData%\Packages\5319275A.WhatsAppDesktop_cv1g1gvanyjgm\LocalState\sessions\{user}\1",
                "",
            ),
            (
                r"%LocalAppData%\Packages\5319275A.WhatsAppDesktop_cv1g1gvanyjgm\LocalCache\EBWebView\Default\Network\Cookies",
                "",
            ),
            (
                r"%LocalAppData%\Packages\5319275A.WhatsAppDesktop_cv1g1gvanyjgm\LocalCache\EBWebView\Default\IndexedDB\{user}\1",
                "",
            ),
        ],
        others: &[
            r"%LocalAppData%\Packages\5319275A.WhatsAppDesktop_cv1g1gvanyjgm\LocalState\nativeSettings.db",
        ],
        signs_out: &[(
            r"%LocalAppData%\Packages\5319275A.WhatsAppDesktop_cv1g1gvanyjgm\LocalCache\EBWebView\Default\Network\Cookies",
            None,
        )],
        ..NONE
    },
];

/// Does something for every launcher, several at once. Reports all launchers for which it fails.
pub fn for_each(test: impl Fn(&'static Sample) + Sync) {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let failed = std::sync::Mutex::new(Vec::new());
    let work = || {
        while let Some(sample) = SAMPLES.get(next.fetch_add(1, std::sync::atomic::Ordering::SeqCst))
        {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| test(sample)));
            if result.is_err() {
                failed.lock().unwrap().push(sample.key);
            }
        }
    };
    let threads = std::thread::available_parallelism().map_or(4, usize::from);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(work);
        }
    });
    let failed = failed.into_inner().unwrap();
    assert!(failed.is_empty(), "fails for {failed:?}");
}

pub fn sample(key: &str) -> &'static Sample {
    SAMPLES.iter().find(|sample| sample.key == key).unwrap()
}
