//! The pins through Linux' GPIO character device (`/dev/gpiochip*`, its
//! second interface, from Linux 5.10 on).

use std::collections::BTreeMap;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use gpiocdev::line::{Bias, EdgeDetection, EdgeKind, EventClock, Value, Values};
use gpiocdev::request::{Config, Request};
use gpiocdev::{Chip, chip};
use slotpilot_cc_wiring::{Inputs, Pull};

use crate::header::{Clock, Edge, Header, InputLine, InputLines, OutputLine, OutputLines, Taken};
use crate::{OpenError, PINS};

/// Who uses the pins, as other programs (`gpioinfo`) see it.
const CONSUMER: &str = "slotpilot";
/// Where the kernel says what machine this is; readable by everyone.
const MODEL: &str = "/proc/device-tree/model";
/// How many edges the kernel keeps until they are read, for all inputs
/// together: the most it offers.
const KERNEL_BUFFER: u32 = 1024;
/// How many edges to read at once.
const READ_AT_ONCE: usize = 64;

/// The labels of the chip that has the pins of the header: up to the
/// Raspberry Pi 3 and the Zero 2 W, the Raspberry Pi 4, the Raspberry Pi 5.
/// The chips' numbers differ between models and kernels, and other chips
/// (the Raspberry Pi has some of its own) have nothing to do with it.
const LABELS: [&str; 3] = ["pinctrl-bcm2835", "pinctrl-bcm2711", "pinctrl-rp1"];

/// Whether this is a Raspberry Pi.
pub(crate) fn available() -> bool {
    std::fs::read_to_string(MODEL).is_ok_and(|model| is_raspberry_pi(&model))
}

fn is_raspberry_pi(model: &str) -> bool {
    model.starts_with("Raspberry Pi ")
}

/// The chip of the header among `chips`, each with its label or why it
/// cannot be opened.
fn choose(
    chips: impl IntoIterator<Item = (PathBuf, io::Result<String>)>,
) -> Result<PathBuf, OpenError> {
    let mut failure = None;
    for (path, label) in chips {
        match label {
            Ok(label) if LABELS.contains(&label.as_str()) => return Ok(path),
            Ok(label) => tracing::debug!("{}: {label}, not the header", path.display()),
            // It may be the header's.
            Err(error) => {
                failure.get_or_insert((path, error));
            }
        }
    }
    Err(match failure {
        Some((path, error)) if error.kind() == io::ErrorKind::PermissionDenied => {
            OpenError::Access(path)
        }
        Some((_, error)) => OpenError::Io(error),
        None => OpenError::NoChip,
    })
}

/// The system's own error.
fn io_error(error: gpiocdev::Error) -> io::Error {
    let errno = match &error {
        gpiocdev::Error::Os(errno) => Some(errno.0),
        gpiocdev::Error::Uapi(_, gpiocdev_uapi::Error::Os(errno)) => Some(errno.0),
        _ => None,
    };
    match errno {
        Some(errno) => io::Error::from_raw_os_error(errno),
        None => io::Error::other(error.to_string()),
    }
}

fn bias(pull: Pull) -> Bias {
    match pull {
        Pull::None => Bias::Disabled,
        Pull::Up => Bias::PullUp,
        Pull::Down => Bias::PullDown,
    }
}

fn value(high: bool) -> Value {
    if high { Value::Active } else { Value::Inactive }
}

/// The clock of the kernel's edge times, `CLOCK_MONOTONIC`.
struct Monotonic;

impl Clock for Monotonic {
    fn now(&self) -> Duration {
        let now = rustix::time::clock_gettime(rustix::time::ClockId::Monotonic);
        Duration::new(
            u64::try_from(now.tv_sec).unwrap_or(0),
            u32::try_from(now.tv_nsec).unwrap_or(0),
        )
    }
}

/// The header of the Raspberry Pi this runs on.
pub(crate) struct PiHeader {
    path: PathBuf,
    chip: Chip,
}

impl PiHeader {
    pub(crate) fn find() -> Result<PiHeader, OpenError> {
        if !available() {
            return Err(OpenError::NotAvailable);
        }
        let label = |path: &PathBuf| Ok(Chip::from_path(path)?.info()?.label);
        let chips = chip::chips().map_err(|e| OpenError::Io(io_error(e)))?;
        let path = choose(chips.into_iter().map(|path| {
            let label = label(&path).map_err(io_error);
            (path, label)
        }))?;
        let chip = Chip::from_path(&path).map_err(|e| OpenError::Io(io_error(e)))?;
        tracing::debug!("the header is {}", path.display());
        Ok(PiHeader { path, chip })
    }

    /// Asks for the lines `set_up` says; `None` if there are none, which
    /// the kernel refuses.
    fn ask(&self, pins: &[u8], config: Config) -> Result<Option<Request>, OpenError> {
        if pins.is_empty() {
            return Ok(None);
        }
        let asked = Request::from_config(config)
            .on_chip(&self.path)
            .with_consumer(CONSUMER)
            .with_kernel_event_buffer_size(KERNEL_BUFFER)
            .with_user_event_buffer_size(READ_AT_ONCE)
            .request();
        asked.map(Some).map_err(|error| {
            let error = io_error(error);
            // Taken since they were looked at.
            let taken = (error.kind() == io::ErrorKind::ResourceBusy)
                .then(|| self.in_use().ok())
                .flatten()
                .and_then(|used| {
                    let pin = *pins.iter().find(|pin| used.contains_key(pin))?;
                    Some(OpenError::InUse {
                        pin,
                        by: used[&pin].clone(),
                    })
                });
            taken.unwrap_or(OpenError::Io(error))
        })
    }
}

impl Header for PiHeader {
    fn in_use(&self) -> Result<BTreeMap<u8, String>, OpenError> {
        let mut used = BTreeMap::new();
        for pin in PINS {
            let info = self
                .chip
                .line_info(u32::from(pin))
                .map_err(|e| OpenError::Io(io_error(e)))?;
            if info.used {
                used.insert(pin, info.consumer);
            }
        }
        Ok(used)
    }

    fn request(&self, inputs: &[InputLine], outputs: &[OutputLine]) -> Result<Taken, OpenError> {
        let mut config = Config::default();
        for input in inputs {
            config
                .with_line(u32::from(input.pin))
                .as_input()
                .with_bias(bias(input.pull))
                .with_edge_detection(EdgeDetection::BothEdges)
                .with_event_clock(EventClock::Monotonic);
        }
        let pins: Vec<u8> = inputs.iter().map(|input| input.pin).collect();
        let input_lines = Lines {
            request: self.ask(&pins, config)?,
            pins,
        };
        let mut config = Config::default();
        for output in outputs {
            config
                .with_line(u32::from(output.pin))
                .as_output(value(output.high))
                .with_bias(bias(output.pull));
        }
        let pins: Vec<u8> = outputs.iter().map(|output| output.pin).collect();
        let output_lines = Lines {
            request: self.ask(&pins, config)?,
            pins,
        };
        Ok((Box::new(input_lines), Box::new(output_lines)))
    }

    fn clock(&self) -> Arc<dyn Clock> {
        Arc::new(Monotonic)
    }
}

/// Lines taken, `None` without any.
struct Lines {
    request: Option<Request>,
    pins: Vec<u8>,
}

impl InputLines for Lines {
    fn wait(&mut self, timeout: Duration) -> io::Result<()> {
        let Some(request) = &self.request else {
            std::thread::sleep(timeout);
            return Ok(());
        };
        match request.wait_edge_event(timeout).map_err(io_error) {
            Err(error) if error.kind() != io::ErrorKind::Interrupted => Err(error),
            _ => Ok(()),
        }
    }

    fn edges(&mut self, limit: usize) -> io::Result<Vec<Edge>> {
        let mut edges = Vec::new();
        let Some(request) = &self.request else {
            return Ok(edges);
        };
        // What was read from the kernel is always taken in whole.
        let mut buffer = request.edge_events();
        while !buffer.is_empty() || (edges.len() < limit && buffer.has_event().map_err(io_error)?) {
            let event = buffer.read_event().map_err(io_error)?;
            let Ok(pin) = u8::try_from(event.offset) else {
                continue;
            };
            edges.push(Edge {
                pin,
                high: event.kind == EdgeKind::Rising,
                at: Duration::from_nanos(event.timestamp_ns),
                seq: event.seqno,
                pin_seq: event.line_seqno,
            });
        }
        Ok(edges)
    }

    fn levels(&mut self) -> io::Result<Inputs> {
        let Some(request) = &self.request else {
            return Ok(0);
        };
        let offsets: Vec<u32> = self.pins.iter().map(|&pin| u32::from(pin)).collect();
        let mut values = Values::from_offsets(&offsets);
        request.values(&mut values).map_err(io_error)?;
        Ok(self
            .pins
            .iter()
            .filter(|&&pin| values.get(u32::from(pin)) == Some(Value::Active))
            .fold(0, |levels, pin| levels | 1 << (pin - 1)))
    }
}

impl OutputLines for Lines {
    fn set(&mut self, levels: &BTreeMap<u8, bool>) -> io::Result<()> {
        let Some(request) = &self.request else {
            return Ok(());
        };
        let mut values = Values::default();
        for (&pin, &high) in levels {
            values.set(u32::from(pin), value(high));
        }
        request.set_values(&values).map_err(io_error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chips(labels: &[(&str, Result<&str, io::ErrorKind>)]) -> Vec<(PathBuf, io::Result<String>)> {
        labels
            .iter()
            .map(|(path, label)| (path.into(), label.map(str::to_owned).map_err(Into::into)))
            .collect()
    }

    #[test]
    fn the_header_is_found_by_its_label_whatever_its_number() {
        let found = |labels: &[_]| choose(chips(labels)).unwrap();
        assert_eq!(
            found(&[
                ("/dev/gpiochip0", Ok("gpio-brcmstb@107d508500")),
                ("/dev/gpiochip4", Ok("pinctrl-rp1")),
            ]),
            PathBuf::from("/dev/gpiochip4")
        );
        assert_eq!(
            found(&[
                ("/dev/gpiochip0", Ok("pinctrl-bcm2711")),
                ("/dev/gpiochip1", Ok("raspberrypi-exp-gpio")),
            ]),
            PathBuf::from("/dev/gpiochip0")
        );
        assert_eq!(
            found(&[("/dev/gpiochip0", Ok("pinctrl-bcm2835"))]),
            PathBuf::from("/dev/gpiochip0")
        );
    }

    #[test]
    fn a_chip_that_may_not_be_opened_is_told_apart_from_none() {
        use io::ErrorKind::PermissionDenied;
        assert!(matches!(
            choose(chips(&[("/dev/gpiochip0", Ok("INT34C5:00"))])),
            Err(OpenError::NoChip)
        ));
        assert!(matches!(choose(Vec::new()), Err(OpenError::NoChip)));
        assert!(matches!(
            choose(chips(&[("/dev/gpiochip0", Err(PermissionDenied))])),
            Err(OpenError::Access(path)) if path == *"/dev/gpiochip0"
        ));
        // Another chip's does not matter once the header is found.
        assert!(
            choose(chips(&[
                ("/dev/gpiochip0", Err(PermissionDenied)),
                ("/dev/gpiochip1", Ok("pinctrl-rp1")),
            ]))
            .is_ok()
        );
    }

    #[test]
    fn a_raspberry_pi_is_known_by_its_model() {
        for model in [
            "Raspberry Pi 4 Model B Rev 1.4\0",
            "Raspberry Pi Zero 2 W Rev 1.0\0",
        ] {
            assert!(is_raspberry_pi(model), "{model}");
        }
        assert!(!is_raspberry_pi("Radxa ROCK 5B\0"));
        assert!(!is_raspberry_pi(""));
    }

    #[test]
    fn the_systems_error_is_kept() {
        let busy = gpiocdev::Error::Uapi(
            gpiocdev::UapiCall::GetLine,
            gpiocdev_uapi::Error::Os(gpiocdev_uapi::Errno(16)),
        );
        assert_eq!(io_error(busy).kind(), io::ErrorKind::ResourceBusy);
        let denied = gpiocdev::Error::from(io::Error::from_raw_os_error(13));
        assert_eq!(io_error(denied).kind(), io::ErrorKind::PermissionDenied);
    }

    #[test]
    fn the_clock_is_the_one_instants_are_taken_from() {
        let clock = Monotonic;
        let before = std::time::Instant::now();
        let start = clock.now();
        std::thread::sleep(Duration::from_millis(5));
        let passed = clock.now() - start;
        assert!(passed >= Duration::from_millis(5), "{passed:?}");
        assert!(passed <= before.elapsed());
    }
}
