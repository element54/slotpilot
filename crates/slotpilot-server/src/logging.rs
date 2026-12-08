//! The console log: warnings and errors always, more with `-v`, or what
//! `RUST_LOG` says.

use std::io::IsTerminal;
use std::str::FromStr;

use tracing::level_filters::LevelFilter;
use tracing_subscriber::filter::Targets;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

/// The prefix of the targets of SlotPilot's own crates.
const OWN: &str = "slotpilot";

/// What is logged for the number of `-v`: the service's own crates one
/// level more than the libraries it uses, whose details are rarely wanted.
pub fn filter(verbosity: u8) -> Targets {
    let (own, others) = match verbosity {
        0 => (LevelFilter::WARN, LevelFilter::WARN),
        1 => (LevelFilter::INFO, LevelFilter::WARN),
        2 => (LevelFilter::DEBUG, LevelFilter::INFO),
        _ => (LevelFilter::TRACE, LevelFilter::TRACE),
    };
    Targets::new().with_default(others).with_target(OWN, own)
}

/// The filter `RUST_LOG` asks for, if set and readable, e.g.
/// `slotpilot_server=debug,warn`; else the one for `verbosity`. The error
/// says why `RUST_LOG` was not used.
pub fn choose(verbosity: u8, rust_log: Option<&str>) -> (Targets, Option<String>) {
    match rust_log.map(str::trim).filter(|value| !value.is_empty()) {
        None => (filter(verbosity), None),
        Some(value) => match Targets::from_str(value) {
            Ok(targets) => (targets, None),
            Err(error) => (
                filter(verbosity),
                Some(format!("RUST_LOG ignored ({value}): {error}")),
            ),
        },
    }
}

/// Starts the console log on stderr.
pub fn init(verbosity: u8) {
    let rust_log = std::env::var("RUST_LOG").ok();
    let (targets, problem) = choose(verbosity, rust_log.as_deref());
    let console = tracing_subscriber::fmt::layer()
        .with_writer(std::io::stderr)
        .with_ansi(std::io::stderr().is_terminal());
    tracing_subscriber::registry()
        .with(targets)
        .with(console)
        .init();
    if let Some(problem) = problem {
        tracing::warn!("{problem}");
    }
}

#[cfg(test)]
mod tests {
    use tracing::Level;

    use super::*;

    fn shows(targets: &Targets, target: &str, level: Level) -> bool {
        targets.would_enable(target, &level)
    }

    #[test]
    fn warnings_and_errors_are_always_shown() {
        let quiet = filter(0);
        for target in ["slotpilot_server::app", "slotpilot_store", "hyper"] {
            assert!(shows(&quiet, target, Level::ERROR));
            assert!(shows(&quiet, target, Level::WARN));
            assert!(!shows(&quiet, target, Level::INFO));
        }
    }

    #[test]
    fn each_v_shows_more_of_slotpilot_than_of_the_libraries() {
        let one = filter(1);
        assert!(shows(&one, "slotpilot_server::connector", Level::INFO));
        assert!(!shows(&one, "slotpilot_server", Level::DEBUG));
        assert!(!shows(&one, "hyper", Level::INFO));

        let two = filter(2);
        assert!(shows(&two, "slotpilot_store::backup", Level::DEBUG));
        assert!(!shows(&two, "slotpilot_store", Level::TRACE));
        assert!(shows(&two, "hyper", Level::INFO));
        assert!(!shows(&two, "hyper", Level::DEBUG));

        let three = filter(3);
        assert!(shows(&three, "slotpilot_server", Level::TRACE));
        assert!(shows(&three, "hyper", Level::TRACE));
        assert_eq!(filter(9), three);
    }

    #[test]
    fn rust_log_overrides_the_flags() {
        let (targets, problem) = choose(0, Some("slotpilot_server=debug"));
        assert!(problem.is_none());
        assert!(shows(&targets, "slotpilot_server::app", Level::DEBUG));

        let (targets, problem) = choose(1, Some("  "));
        assert!(problem.is_none());
        assert_eq!(targets, filter(1));
    }

    #[test]
    fn an_unreadable_rust_log_falls_back_to_the_flags() {
        let (targets, problem) = choose(1, Some("slotpilot=loud"));
        assert_eq!(targets, filter(1));
        assert!(problem.unwrap().contains("slotpilot=loud"));
    }
}
