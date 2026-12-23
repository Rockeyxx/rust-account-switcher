//! The app's own part of a Steam switch. The made-up Steam needs no real time, so everything that a
//! clock on the wall sees is the work of the app and of the test.

#[path = "steam/pc.rs"]
#[allow(dead_code, reason = "tests/steam.rs uses the rest")]
mod pc;

use std::fmt::Write as _;
use std::time::Instant;

use pc::{COYOTE, GRIZZLY, Pc, row, save_login, steam_folder, users, write};

#[test]
fn a_switch_with_30_accounts_takes_less_than_a_second() {
    let mut pc = Pc::new();
    let mut rows = vec![
        row(GRIZZLY, "grizzly", "Grizzly", true, true),
        row(COYOTE, "coyote", "Coyote", true, false),
    ];
    for number in 3..=30 {
        let (id, login) = (76_561_197_960_265_728_u64 + number, format!("user{number}"));
        rows.push(row(&id.to_string(), &login, &login, true, false));
        save_login(&pc.fake, &login);
    }
    write(&pc.fake, &pc.list_file(), &users(&rows));
    // As much as a full log and the one before it.
    let mut log = String::new();
    for number in 0..10_000 {
        let (minute, second) = (number / 60 % 60, number % 60);
        let _ = writeln!(
            log,
            "[2026-12-01 10:{minute:02}:{second:02}] [Logged On, 4, 1] [U:1:{}] \
             RecvMsgClientLogOnResponse() : processing complete\r",
            number % 30 + 1
        );
    }
    for name in ["connection_log.txt", "connection_log.previous.txt"] {
        write(
            &pc.fake,
            &steam_folder(&pc.fake).join("logs").join(name),
            &log,
        );
    }
    assert_eq!(pc.rows().len(), 30);

    let begin = Instant::now();
    assert_eq!(pc.switch_to(COYOTE), "switched to coyote");
    assert_eq!(pc.rows().len(), 30);
    let took = begin.elapsed();
    println!("a switch and the list took {took:?}");
    assert!(took.as_millis() < 1000, "{took:?}");
}
