//! What must not leave the computer, gathered from the database, the race
//! and the computer itself.

use std::net::IpAddr;
use std::path::PathBuf;

use serde_json::Value;
use slotpilot_store::{Database, DbError, DriverName};

use super::scrub::{Known, Person};
use crate::protocol::{DriverRef, LaneEntry};

/// Everyone the service knows and the secrets it keeps in the clear. The
/// numbers in the placeholders are the ids the log names them by. `lanes`
/// are those of the race set up or under way, which may have drivers
/// deleted since.
pub fn from_database(db: &Database, lanes: &[LaneEntry]) -> Result<Known, DbError> {
    let mut people = Vec::new();
    for user in db.users()? {
        people.push(person("User", user.id, [Some(user.name)]));
    }
    for driver in db.drivers()? {
        let names = driver_names(&driver.name, driver.spoken_name);
        let short = [Some(driver.short_name)];
        people.push(person(
            "Driver",
            driver.id.0,
            names.into_iter().chain(short),
        ));
    }
    for team in db.teams()? {
        let names = [Some(team.name), team.spoken_name, Some(team.short_name)];
        people.push(person("Team", team.id.0, names));
    }
    for lane in lanes {
        for driver in lane.driver.iter().chain(&lane.drivers) {
            let DriverRef {
                id,
                name,
                first_name,
                last_name,
                short_name,
                spoken_name,
                ..
            } = driver.clone();
            let names = [
                Some(name),
                Some(first_name),
                last_name,
                spoken_name,
                Some(short_name),
            ];
            people.push(person("Driver", id, names));
        }
        if let Some(team) = lane.team.clone() {
            // Drivers put together for the lane have no team saved.
            let names = [Some(team.name), team.spoken_name, Some(team.short_name)];
            people.push(person("Team", team.id.unwrap_or(0), names));
        }
    }
    for signup in db.signups()? {
        let names = driver_names(&signup.name, signup.spoken_name);
        people.push(person("Guest", signup.id.0, names));
    }
    let desk = db.signup_desk()?;
    let mut secrets: Vec<String> = desk.key.into_iter().collect();
    if let Some(wifi) = desk.wifi {
        secrets.extend(wifi.password);
        people.push(Person {
            placeholder: "guest-wifi".to_owned(),
            names: vec![wifi.name],
        });
    }
    Ok(Known { secrets, people })
}

fn person(what: &str, id: i64, names: impl IntoIterator<Item = Option<String>>) -> Person {
    Person {
        placeholder: format!("{what} {id}"),
        names: names.into_iter().flatten().collect(),
    }
}

fn driver_names(name: &DriverName, spoken: Option<String>) -> [Option<String>; 4] {
    [
        Some(name.full()),
        Some(name.first.clone()),
        name.last.clone(),
        spoken,
    ]
}

/// The computer's name and that of the user the service runs as.
pub fn of_this_computer() -> Vec<Person> {
    let home = std::env::home_dir();
    let user = ["USER", "LOGNAME", "USERNAME"]
        .iter()
        .filter_map(|name| std::env::var(name).ok())
        .chain(home.and_then(|home| home.file_name()?.to_str().map(str::to_owned)))
        // Tells nothing, and is a word of paths.
        .filter(|name| name != "root")
        .collect();
    vec![
        Person {
            placeholder: "this-computer".to_owned(),
            names: with_first_label(computer_name()),
        },
        Person {
            placeholder: "home-user".to_owned(),
            names: user,
        },
    ]
}

/// The names of the hosts a track profile's devices are at; one that is
/// only a word stands in the logs like any other.
pub fn of_hosts(track: &Value) -> Vec<Person> {
    let mut hosts = Vec::new();
    find_hosts(track, &mut hosts);
    hosts
        .into_iter()
        .filter(|host| host.parse::<IpAddr>().is_err() && host != "localhost")
        .enumerate()
        .map(|(index, host)| Person {
            placeholder: format!("device-host-{}", index + 1),
            names: with_first_label(Some(host)),
        })
        .collect()
}

fn find_hosts(value: &Value, found: &mut Vec<String>) {
    match value {
        Value::Object(fields) => fields.iter().for_each(|(key, value)| match value {
            Value::String(host) if key == "host" => found.push(host.clone()),
            value => find_hosts(value, found),
        }),
        Value::Array(items) => items.iter().for_each(|item| find_hosts(item, found)),
        _ => {}
    }
}

/// `pc.club.example` and `pc`.
fn with_first_label(host: Option<String>) -> Vec<String> {
    let Some(host) = host.filter(|host| !host.is_empty()) else {
        return Vec::new();
    };
    match host.split_once('.') {
        Some((first, _)) => vec![host.clone(), first.to_owned()],
        None => vec![host],
    }
}

#[cfg(unix)]
fn computer_name() -> Option<String> {
    let name = rustix::system::uname().nodename().to_str().ok()?.to_owned();
    Some(name)
}

#[cfg(not(unix))]
fn computer_name() -> Option<String> {
    std::env::var("COMPUTERNAME").ok()
}

/// What the program was started with: its options and the variables that
/// change how it runs.
pub fn start_options() -> Vec<String> {
    let options: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|option| PathBuf::from(option).display().to_string())
        .collect();
    let options = (!options.is_empty()).then(|| options.join(" "));
    let variables = std::env::vars_os().filter_map(|(name, value)| {
        let name = name.to_str()?;
        let counts = name.starts_with("SLOTPILOT_") || name == "RUST_LOG";
        counts.then(|| format!("{name}={}", PathBuf::from(value).display()))
    });
    let mut variables: Vec<String> = variables.collect();
    variables.sort_unstable();
    options.into_iter().chain(variables).collect()
}

/// The system's own name and version, e.g. `Debian GNU/Linux 13 (trixie)`,
/// where a file tells.
pub fn system_name() -> Option<String> {
    let release = std::fs::read_to_string("/etc/os-release").ok()?;
    let name = release
        .lines()
        .find_map(|line| line.strip_prefix("PRETTY_NAME="))?;
    Some(name.trim_matches('"').to_owned())
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use slotpilot_store::{DriverInput, SignupCar, SignupInput, TeamInput, Wifi};

    use super::*;

    fn find<'a>(known: &'a Known, placeholder: &str) -> &'a [String] {
        &known
            .people
            .iter()
            .find(|person| person.placeholder == placeholder)
            .unwrap()
            .names
    }

    #[test]
    fn everyone_the_service_knows_is_gathered() {
        let mut db = Database::open_in_memory().unwrap();
        db.create_first_admin("Bert", "hash").unwrap();
        let driver = db
            .create_driver(&DriverInput {
                first_name: "Anna".to_owned(),
                last_name: Some("Muster".to_owned()),
                short_name: "AMU".to_owned(),
                spoken_name: Some("Änn".to_owned()),
                ..DriverInput::default()
            })
            .unwrap();
        db.create_team(&TeamInput {
            name: "Blitz".to_owned(),
            short_name: "BLZ".to_owned(),
            ..TeamInput::default()
        })
        .unwrap();
        db.open_signup("k7Qx2", 0, 4).unwrap();
        db.set_signup_wifi(Some(&Wifi {
            name: "Club".to_owned(),
            password: Some("hunter22".to_owned()),
        }))
        .unwrap();
        db.create_signup(
            &SignupInput {
                first_name: "Gina".to_owned(),
                last_name: None,
                spoken_name: None,
                car: SignupCar::None,
            },
            "token-hash",
            0,
        )
        .unwrap();
        let known = from_database(&db, &[]).unwrap();
        assert_eq!(known.secrets, ["k7Qx2", "hunter22"]);
        let anna = format!("Driver {}", driver.id.0);
        assert_eq!(
            find(&known, &anna),
            ["Anna Muster", "Anna", "Muster", "Änn", "AMU"]
        );
        assert_eq!(find(&known, "Team 1"), ["Blitz", "BLZ"]);
        assert_eq!(find(&known, "User 1"), ["Bert"]);
        assert_eq!(find(&known, "Guest 1"), ["Gina", "Gina"]);
        assert_eq!(find(&known, "guest-wifi"), ["Club"]);
    }

    #[test]
    fn hosts_come_from_the_track_profile() {
        let track = json!({"devices": [
            {"connection": {"host": "box.club.example"}},
            {"connection": {"host": "10.0.0.7"}},
            {"connection": {"host": "clubbox"}},
        ]});
        let hosts = of_hosts(&track);
        assert_eq!(hosts.len(), 2);
        assert_eq!(hosts[0].placeholder, "device-host-1");
        assert_eq!(hosts[0].names, ["box.club.example", "box"]);
        assert_eq!(hosts[1].names, ["clubbox"]);
    }

    #[test]
    fn the_computer_has_a_name() {
        let people = of_this_computer();
        assert!(!people[0].names.is_empty());
    }
}
