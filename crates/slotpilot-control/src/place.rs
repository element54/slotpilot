//! Where the service listens and keeps its data.

use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;

/// The environment variable with the address to listen on.
pub const ADDR_VAR: &str = "SLOTPILOT_ADDR";
/// Where the service listens without [`ADDR_VAR`].
pub const DEFAULT_ADDR: &str = "0.0.0.0:8080";
/// The environment variable with the data folder.
pub const DATA_DIR_VAR: &str = "SLOTPILOT_DATA_DIR";

/// The address to listen on: `value` (of [`ADDR_VAR`]), else
/// [`DEFAULT_ADDR`]. The error says what is wrong with it.
pub fn listen_addr(value: Option<&str>) -> Result<SocketAddr, String> {
    let text = value.unwrap_or(DEFAULT_ADDR);
    text.parse()
        .map_err(|_| format!("{ADDR_VAR} is a socket address such as {DEFAULT_ADDR}, not {text}"))
}

/// The address of the service as a browser on the same machine reaches
/// it: `localhost` if it listens on every address.
pub fn base_url(addr: SocketAddr) -> String {
    if addr.ip().is_unspecified() {
        format!("http://localhost:{}", addr.port())
    } else {
        url_of(addr.ip(), addr.port())
    }
}

/// The address of the service at `ip`.
pub fn url_of(ip: IpAddr, port: u16) -> String {
    match ip {
        IpAddr::V4(ip) => format!("http://{ip}:{port}"),
        IpAddr::V6(ip) => format!("http://[{ip}]:{port}"),
    }
}

/// The data folder: [`DATA_DIR_VAR`], else the system's configuration
/// folder; `None` if the system has none.
pub fn data_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os(DATA_DIR_VAR) {
        return Some(dir.into());
    }
    let name = if cfg!(target_os = "linux") {
        "slotpilot"
    } else {
        "SlotPilot"
    };
    Some(dirs::config_dir()?.join(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_address_comes_from_the_environment_or_is_the_default() {
        assert_eq!(listen_addr(None).unwrap().port(), 8080);
        assert_eq!(listen_addr(Some("127.0.0.1:9000")).unwrap().port(), 9000);
        let error = listen_addr(Some("9000")).unwrap_err();
        assert!(error.contains("SLOTPILOT_ADDR"), "{error}");
        assert!(error.contains("9000"), "{error}");
    }

    #[test]
    fn this_machine_reaches_the_service_where_it_listens() {
        for (addr, url) in [
            ("0.0.0.0:8080", "http://localhost:8080"),
            ("[::]:9000", "http://localhost:9000"),
            ("127.0.0.1:8080", "http://127.0.0.1:8080"),
            ("192.168.1.20:8080", "http://192.168.1.20:8080"),
            ("[::1]:8080", "http://[::1]:8080"),
        ] {
            assert_eq!(base_url(addr.parse().unwrap()), url);
        }
    }
}
