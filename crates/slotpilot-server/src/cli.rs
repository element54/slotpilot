//! The command line: without arguments the service starts; tasks for the
//! service machine are subcommands.

pub const USAGE: &str = "\
usage:
  slotpilot-server                            start the service
  slotpilot-server reset-password <username>  give a user a new random password
  slotpilot-server help                       show this text";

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

/// Reads the arguments after the program name.
pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Command, String> {
    let mut args = args.into_iter();
    let command = match args.next().as_deref() {
        None => Command::Serve,
        Some("reset-password") => match args.next() {
            Some(name) => Command::ResetPassword { name },
            None => return Err("reset-password needs a user name".into()),
        },
        Some("help" | "--help" | "-h") => Command::Help,
        Some(other) => return Err(format!("unknown command: {other}")),
    };
    match args.next() {
        Some(extra) => Err(format!("unexpected argument: {extra}")),
        None => Ok(command),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_str(args: &[&str]) -> Result<Command, String> {
        parse(args.iter().map(|arg| arg.to_string()))
    }

    #[test]
    fn no_arguments_start_the_service() {
        assert_eq!(parse_str(&[]), Ok(Command::Serve));
    }

    #[test]
    fn reset_password_takes_a_user_name() {
        assert_eq!(
            parse_str(&["reset-password", "Anna"]),
            Ok(Command::ResetPassword {
                name: "Anna".into()
            })
        );
        assert!(parse_str(&["reset-password"]).is_err());
        assert!(parse_str(&["reset-password", "Anna", "Bert"]).is_err());
    }

    #[test]
    fn help_and_unknown_commands() {
        assert_eq!(parse_str(&["--help"]), Ok(Command::Help));
        assert_eq!(parse_str(&["help"]), Ok(Command::Help));
        assert!(parse_str(&["serve-faster"]).is_err());
    }
}
