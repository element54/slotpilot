//! The command line: without arguments the service starts; tasks for the
//! service machine are subcommands.

use std::path::PathBuf;

pub const USAGE: &str = "\
usage:
  slotpilot-server [options]                  start the service
  slotpilot-server reset-password <username>  give a user a new random password
  slotpilot-server help                       show this text

options for starting the service:
  -v, --verbose  log more on the console: -v what happens, -vv details,
                 -vvv everything; warnings and errors are always shown.
                 RUST_LOG (e.g. slotpilot_server=debug) overrides it
  --log-dir <folder>
                 also log to a file per day in <folder>; the newest 30
                 files are kept
  --log-level <level>
                 what the file gets: error, warn, info, debug, trace, or
                 targets such as info,slotpilot=debug; without it,
                 everything of SlotPilot and info of the libraries
  --controller-log <folder>
                 write everything said with the track controller (bytes
                 and what became of them) to a new file in <folder>
  --no-browser   open no browser after the start, whatever the browser
                 settings say
  --skip-update-backup
                 bring the database of an older version up to date
                 without the backup made before; for when that backup
                 fails. Also for reset-password

environment variables:
  SLOTPILOT_ADDR      address to listen on (default 0.0.0.0:8080)
  SLOTPILOT_DATA_DIR  folder for profiles, the database, photos and voices
                      (default ~/.config/slotpilot on Linux,
                      %APPDATA%\\SlotPilot on Windows,
                      ~/Library/Application Support/SlotPilot on macOS);
                      also used by reset-password
  SLOTPILOT_UI_DIR    serve the browser UI from this folder instead of the
                      built-in one
  SLOTPILOT_DOCS_DIR  serve the user handbook (/docs) from this folder
                      instead of the built-in one
  SLOTPILOT_PIPER     the Piper program for announcements (default: piper
                      on the PATH); voices in <data dir>/voices/<lang>/
  SLOTPILOT_ESPEAK    the eSpeak NG program, used without Piper (default:
                      espeak-ng on the PATH)
  SLOTPILOT_VOICES_URL
                      where the voice list (voices.json) and the Piper
                      voices are downloaded from (default: the official
                      collection,
                      https://huggingface.co/rhasspy/piper-voices/resolve/main/)
  SLOTPILOT_SUPERVISED
                      1: a supervisor restarts the service, so a restart
                      ends it with exit code 75 (default: not set)
  RUST_LOG            what the console logs, overriding -v";

/// What the command line asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cli {
    pub command: Command,
    /// How often `-v` was given.
    pub verbosity: u8,
    /// The folder for the controller log, if one is wanted.
    pub controller_log: Option<PathBuf>,
    /// The folder for the log files, if wanted.
    pub log_dir: Option<PathBuf>,
    /// What the log files get, as given; `None`: the default.
    pub log_level: Option<String>,
    /// Whether `--no-browser` was given: no browser opens after the start.
    pub no_browser: bool,
    /// Whether `--skip-update-backup` was given: the database is brought
    /// up to date without the backup made before.
    pub skip_update_backup: bool,
    /// Whether a program controls the service through its standard input and
    /// output (see `control.rs`). Left out of [`USAGE`]: not for people.
    pub control: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Serve,
    /// Give the user a new random password and print it. Does not start
    /// the service.
    ResetPassword {
        name: String,
    },
    Help,
}

const CONTROLLER_LOG: &str = "--controller-log";
const LOG_DIR: &str = "--log-dir";
const LOG_LEVEL: &str = "--log-level";
const NO_BROWSER: &str = "--no-browser";
const SKIP_UPDATE_BACKUP: &str = "--skip-update-backup";
const CONTROL: &str = slotpilot_control::CONTROL_FLAG;
/// Options that take a value, as `--name value` or `--name=value`.
const VALUE_OPTIONS: [&str; 3] = [CONTROLLER_LOG, LOG_DIR, LOG_LEVEL];

/// Reads the arguments after the program name. Options may stand
/// anywhere; `-v` also repeated as `-vv`.
pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Cli, String> {
    let mut verbosity: u8 = 0;
    let mut no_browser = false;
    let mut skip_update_backup = false;
    let mut control = false;
    let mut values: [Option<String>; 3] = Default::default();
    let mut words = Vec::new();
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        if arg == "--verbose" {
            verbosity = verbosity.saturating_add(1);
            continue;
        }
        if arg == NO_BROWSER {
            no_browser = true;
            continue;
        }
        if arg == CONTROL {
            control = true;
            continue;
        }
        if arg == SKIP_UPDATE_BACKUP {
            skip_update_backup = true;
            continue;
        }
        if let Some(flags) = arg.strip_prefix('-')
            && !flags.is_empty()
            && flags.chars().all(|flag| flag == 'v')
        {
            verbosity = verbosity.saturating_add(u8::try_from(flags.len()).unwrap_or(u8::MAX));
            continue;
        }
        let option = VALUE_OPTIONS.iter().position(|name| {
            arg == *name
                || arg
                    .strip_prefix(name)
                    .is_some_and(|rest| rest.starts_with('='))
        });
        let Some(option) = option else {
            words.push(arg);
            continue;
        };
        let name = VALUE_OPTIONS[option];
        let value = match arg
            .strip_prefix(name)
            .and_then(|rest| rest.strip_prefix('='))
        {
            Some(value) => value.to_owned(),
            None => args.next().unwrap_or_default(),
        };
        if value.is_empty() {
            return Err(format!("{name} needs a value"));
        }
        if values[option].replace(value).is_some() {
            return Err(format!("{name} given twice"));
        }
    }
    let mut words = words.into_iter();
    let command = match words.next().as_deref() {
        None => Command::Serve,
        Some("reset-password") => match words.next() {
            Some(name) => Command::ResetPassword { name },
            None => return Err("reset-password needs a user name".into()),
        },
        Some("help" | "--help" | "-h") => Command::Help,
        Some(other) if other.starts_with('-') => return Err(format!("unknown option: {other}")),
        Some(other) => return Err(format!("unknown command: {other}")),
    };
    if let Some(extra) = words.next() {
        return Err(format!("unexpected argument: {extra}"));
    }
    let [controller_log, log_dir, log_level] = values;
    if let Some(index) = [&controller_log, &log_dir, &log_level]
        .iter()
        .position(|value| value.is_some())
        && command != Command::Serve
    {
        return Err(format!(
            "{} is only for starting the service",
            VALUE_OPTIONS[index]
        ));
    }
    for (given, name) in [(no_browser, NO_BROWSER), (control, CONTROL)] {
        if given && command != Command::Serve {
            return Err(format!("{name} is only for starting the service"));
        }
    }
    if skip_update_backup && command == Command::Help {
        return Err(format!(
            "{SKIP_UPDATE_BACKUP} is only for starting the service and reset-password"
        ));
    }
    if log_level.is_some() && log_dir.is_none() {
        return Err(format!("{LOG_LEVEL} needs {LOG_DIR}"));
    }
    Ok(Cli {
        command,
        verbosity,
        controller_log: controller_log.map(PathBuf::from),
        log_dir: log_dir.map(PathBuf::from),
        log_level,
        no_browser,
        skip_update_backup,
        control,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_str(args: &[&str]) -> Result<Cli, String> {
        parse(args.iter().map(|arg| arg.to_string()))
    }

    fn command(args: &[&str]) -> Result<Command, String> {
        parse_str(args).map(|cli| cli.command)
    }

    #[test]
    fn no_arguments_start_the_service() {
        assert_eq!(command(&[]), Ok(Command::Serve));
    }

    #[test]
    fn reset_password_takes_a_user_name() {
        assert_eq!(
            command(&["reset-password", "Anna"]),
            Ok(Command::ResetPassword {
                name: "Anna".into()
            })
        );
        assert!(parse_str(&["reset-password"]).is_err());
        assert!(parse_str(&["reset-password", "Anna", "Bert"]).is_err());
    }

    fn verbosity(args: &[&str]) -> Result<u8, String> {
        parse_str(args).map(|cli| cli.verbosity)
    }

    #[test]
    fn verbose_flags_count_anywhere() {
        assert_eq!(verbosity(&[]), Ok(0));
        assert_eq!(verbosity(&["-v"]), Ok(1));
        assert_eq!(verbosity(&["-vv"]), Ok(2));
        assert_eq!(verbosity(&["-v", "--verbose", "-v"]), Ok(3));
        assert_eq!(verbosity(&["reset-password", "-v", "Anna"]), Ok(1));
        assert_eq!(
            parse_str(&["-vvv", "reset-password", "Anna"]).map(|cli| cli.command),
            Ok(Command::ResetPassword {
                name: "Anna".into()
            })
        );
        assert!(parse_str(&["-vx"]).is_err());
        assert!(parse_str(&["-x"]).is_err());
    }

    #[test]
    fn the_controller_log_takes_a_folder() {
        assert_eq!(parse_str(&[]).unwrap().controller_log, None);
        assert_eq!(
            parse_str(&["--controller-log", "logs"])
                .unwrap()
                .controller_log,
            Some(PathBuf::from("logs"))
        );
        assert_eq!(
            parse_str(&["-v", "--controller-log=race logs"]).unwrap(),
            Cli {
                command: Command::Serve,
                verbosity: 1,
                controller_log: Some(PathBuf::from("race logs")),
                log_dir: None,
                log_level: None,
                no_browser: false,
                skip_update_backup: false,
                control: false,
            }
        );
        assert!(parse_str(&["--controller-log"]).is_err());
        assert!(parse_str(&["--controller-log="]).is_err());
        assert!(parse_str(&["--controller-log", "a", "--controller-log", "b"]).is_err());
        // Only the service talks to a controller.
        assert!(parse_str(&["reset-password", "Anna", "--controller-log", "logs"]).is_err());
    }

    #[test]
    fn the_log_file_takes_a_folder_and_its_own_level() {
        let cli = parse_str(&[]).unwrap();
        assert_eq!((cli.log_dir, cli.log_level), (None, None));
        let cli = parse_str(&["--log-dir", "logs"]).unwrap();
        assert_eq!(cli.log_dir, Some(PathBuf::from("logs")));
        assert_eq!(cli.log_level, None);
        let cli = parse_str(&["--log-dir=logs", "--log-level", "info,slotpilot=debug"]).unwrap();
        assert_eq!(cli.log_level.as_deref(), Some("info,slotpilot=debug"));
        assert!(parse_str(&["--log-dir"]).is_err());
        assert!(parse_str(&["--log-dir", "a", "--log-dir", "b"]).is_err());
        // A level for no file is a mistake.
        assert!(parse_str(&["--log-level", "debug"]).is_err());
        assert!(parse_str(&["reset-password", "Anna", "--log-dir", "logs"]).is_err());
    }

    #[test]
    fn no_browser_keeps_the_browser_closed() {
        assert!(!parse_str(&[]).unwrap().no_browser);
        assert!(parse_str(&["--no-browser"]).unwrap().no_browser);
        assert!(parse_str(&["-v", "--no-browser"]).unwrap().no_browser);
        assert!(parse_str(&["reset-password", "Anna", "--no-browser"]).is_err());
        assert!(USAGE.contains("--no-browser"));
    }

    #[test]
    fn the_backup_before_an_update_may_be_skipped_where_the_database_opens() {
        assert!(!parse_str(&[]).unwrap().skip_update_backup);
        assert!(
            parse_str(&["--skip-update-backup"])
                .unwrap()
                .skip_update_backup
        );
        assert!(
            parse_str(&["reset-password", "Anna", "--skip-update-backup"])
                .unwrap()
                .skip_update_backup
        );
        assert!(parse_str(&["help", "--skip-update-backup"]).is_err());
        assert!(USAGE.contains("--skip-update-backup"));
    }

    #[test]
    fn the_control_channel_is_for_programs_only() {
        assert!(!parse_str(&[]).unwrap().control);
        assert!(parse_str(&["--control-stdin"]).unwrap().control);
        assert!(parse_str(&["reset-password", "Anna", "--control-stdin"]).is_err());
        assert!(!USAGE.contains("--control-stdin"));
    }

    /// The `"SLOTPILOT_…"` string literals in the `.rs` files below `dir`.
    fn variables_named_in(dir: &std::path::Path, found: &mut std::collections::BTreeSet<String>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                variables_named_in(&path, found);
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                let text = std::fs::read_to_string(&path).unwrap();
                for (start, _) in text.match_indices("\"SLOTPILOT_") {
                    let rest = &text[start + 1..];
                    let end = rest
                        .find(|c: char| !(c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_'))
                        .unwrap_or(rest.len());
                    if rest[end..].starts_with('"') {
                        found.insert(rest[..end].to_owned());
                    }
                }
            }
        }
    }

    #[test]
    fn help_names_every_environment_variable() {
        // What the service reads: its own sources and those of
        // slotpilot-control, whose constants it reads the address, the
        // data folder and the supervisor with.
        let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut names = std::collections::BTreeSet::new();
        variables_named_in(&crates.join("slotpilot-server/src"), &mut names);
        variables_named_in(&crates.join("slotpilot-control/src"), &mut names);
        assert!(names.contains("SLOTPILOT_ADDR"), "found only {names:?}");
        // Not for people: set by the tray, or read by a test or by debug
        // builds only.
        let unlisted = [
            "SLOTPILOT_CONTROL_LOG_DIR",
            "SLOTPILOT_DEV_RELEASES_URL",
            "SLOTPILOT_TEST_PIPER_VOICES",
        ];
        let missing: Vec<_> = names
            .iter()
            .map(String::as_str)
            .chain(["RUST_LOG"])
            .filter(|name| !unlisted.contains(name) && !USAGE.contains(name))
            .collect();
        assert!(missing.is_empty(), "missing from the help: {missing:?}");
    }

    #[test]
    fn help_says_how_many_log_files_are_kept() {
        let kept = format!("the newest {} files are kept", crate::logging::KEEP_FILES);
        let help = USAGE.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(help.contains(&kept), "the help must say: {kept}");
    }

    #[test]
    fn help_and_unknown_commands() {
        assert_eq!(command(&["--help"]), Ok(Command::Help));
        assert_eq!(command(&["help"]), Ok(Command::Help));
        assert!(parse_str(&["serve-faster"]).is_err());
    }
}
