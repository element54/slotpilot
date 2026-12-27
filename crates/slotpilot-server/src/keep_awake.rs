//! Keeps the computer the service runs on from going to sleep while a run
//! is under way (anything but setup: a run, its start lights, a pause, a
//! run offered for recovery), so a race is not cut short by the power
//! settings of a laptop. On Linux a logind inhibitor lock (idle and
//! sleep), asked for over D-Bus; on Windows `SetThreadExecutionState` and on
//! macOS a power assertion, through the `keepawake` crate. The display is
//! left to the browsers' own wake locks. Where the system refuses (no
//! logind, a policy that does not allow it), the run goes on and the service
//! only logs it.

use std::sync::mpsc;

/// What holds the computer awake while it lives.
type Hold = Box<dyn Send>;

/// Asks the system to stay awake, if it lets the service.
type Holder = Box<dyn FnMut() -> Result<Hold, String> + Send>;

/// The thread that holds the computer awake while it is wanted. It lives
/// as long as the service: on Windows what is asked holds for the thread
/// that asked.
pub struct KeepAwake {
    wanted: mpsc::Sender<bool>,
}

impl KeepAwake {
    /// Starts the thread with the system's own way to stay awake.
    pub fn start() -> Self {
        Self::start_with(Box::new(system_hold))
    }

    /// Starts the thread with `hold` as the way to stay awake.
    fn start_with(mut hold: Holder) -> Self {
        let (wanted, asked) = mpsc::channel::<bool>();
        let spawned = std::thread::Builder::new()
            .name("keep-awake".into())
            .spawn(move || {
                let mut held: Option<Hold> = None;
                let mut refused = false;
                for awake in asked {
                    if !awake {
                        if held.take().is_some() {
                            tracing::debug!("the computer may sleep again");
                        }
                        continue;
                    }
                    if held.is_some() {
                        continue;
                    }
                    match hold() {
                        Ok(hold) => {
                            tracing::debug!("keeping the computer awake during the run");
                            held = Some(hold);
                        }
                        // Said once: the system will not change its mind.
                        Err(error) if !refused => {
                            refused = true;
                            tracing::warn!(
                                "cannot keep the computer from sleeping during the run: {error}"
                            );
                        }
                        Err(error) => tracing::debug!("still cannot keep it awake: {error}"),
                    }
                }
            });
        if let Err(error) = spawned {
            tracing::warn!("cannot keep the computer awake during runs: {error}");
        }
        Self { wanted }
    }

    /// Whether the computer is to stay awake now; only changes count.
    pub fn set(&self, awake: bool) {
        // The thread only ends with the service.
        let _ = self.wanted.send(awake);
    }
}

/// Who keeps the computer awake and why, as the system shows it.
const WHO: &str = "SlotPilot";
const WHY: &str = "A race runs in SlotPilot";

/// The system's own way to stay awake: from idling into sleep and, where
/// the system lets a program, from being put to sleep; the former alone
/// where only that is allowed.
///
/// logind gives a file for each lock and keeps the lock until the file is
/// closed, so the connection is needed only to ask.
#[cfg(target_os = "linux")]
fn system_hold() -> Result<Hold, String> {
    let locks = zbus::block_on(async {
        let connection = zbus::Connection::system().await?;
        let logind = zbus::Proxy::new(
            &connection,
            "org.freedesktop.login1",
            "/org/freedesktop/login1",
            "org.freedesktop.login1.Manager",
        )
        .await?;
        let lock = async |what: &str| -> zbus::Result<zbus::OwnedFd> {
            logind.call("Inhibit", &(what, WHO, WHY, "block")).await
        };
        let mut locks = vec![lock("idle").await?];
        match lock("sleep").await {
            Ok(sleep) => locks.push(sleep),
            Err(error) => tracing::debug!("only kept from idling into sleep: {error}"),
        }
        let _ = connection.close().await;
        Ok(locks)
    });
    locks
        .map(|locks| Box::new(locks) as Hold)
        .map_err(|error: zbus::Error| error.to_string())
}

/// The system's own way to stay awake, as on Linux.
#[cfg(not(target_os = "linux"))]
fn system_hold() -> Result<Hold, String> {
    let builder = || {
        let mut builder = keepawake::Builder::default();
        builder
            .idle(true)
            .reason(WHY)
            .app_name(WHO)
            .app_reverse_domain("io.github.element54.slotpilot");
        builder
    };
    match builder().sleep(true).create() {
        Ok(awake) => Ok(Box::new(awake)),
        Err(error) => match builder().create() {
            Ok(awake) => {
                tracing::debug!("only kept from idling into sleep: {error}");
                Ok(Box::new(awake))
            }
            Err(error) => Err(error.to_string()),
        },
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use super::*;

    /// A hold that counts how many are alive.
    struct Counted(Arc<Mutex<i32>>);

    impl Drop for Counted {
        fn drop(&mut self) {
            *self.0.lock().unwrap() -= 1;
        }
    }

    fn until(check: impl Fn() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !check() {
            assert!(Instant::now() < deadline, "never got there");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn the_computer_is_held_awake_once_while_wanted() {
        let alive = Arc::new(Mutex::new(0));
        let asked = Arc::new(Mutex::new(0));
        let (count, times) = (alive.clone(), asked.clone());
        let awake = KeepAwake::start_with(Box::new(move || {
            *times.lock().unwrap() += 1;
            *count.lock().unwrap() += 1;
            Ok(Box::new(Counted(count.clone())) as Hold)
        }));
        awake.set(true);
        awake.set(true);
        until(|| *alive.lock().unwrap() == 1);
        awake.set(false);
        until(|| *alive.lock().unwrap() == 0);
        awake.set(true);
        until(|| *alive.lock().unwrap() == 1);
        assert_eq!(*asked.lock().unwrap(), 2);
    }

    /// The locks of this process that logind lists, and what they are for.
    #[cfg(target_os = "linux")]
    fn own_locks() -> Vec<String> {
        type Lock = (String, String, String, String, u32, u32);
        let locks: Vec<Lock> = zbus::block_on(async {
            let connection = zbus::Connection::system().await?;
            let path = "/org/freedesktop/login1";
            let interface = Some("org.freedesktop.login1.Manager");
            let answer = connection
                .call_method(
                    Some("org.freedesktop.login1"),
                    path,
                    interface,
                    "ListInhibitors",
                    &(),
                )
                .await?;
            answer.body().deserialize()
        })
        .unwrap();
        let own = locks
            .into_iter()
            .filter(|lock| lock.5 == std::process::id());
        own.map(|(what, who, ..)| format!("{who}: {what}"))
            .collect()
    }

    /// Asks the real logind; run with `--ignored`.
    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "needs logind and a login session"]
    fn logind_keeps_the_locks_while_they_are_held() {
        let hold = system_hold().unwrap();
        let mut locks = own_locks();
        locks.sort();
        assert_eq!(locks, ["SlotPilot: idle", "SlotPilot: sleep"]);
        drop(hold);
        until(|| own_locks().is_empty());
    }

    #[test]
    fn a_system_that_refuses_is_asked_again_at_the_next_run() {
        let asked = Arc::new(Mutex::new(0));
        let times = asked.clone();
        let awake = KeepAwake::start_with(Box::new(move || {
            *times.lock().unwrap() += 1;
            Err("not allowed".into())
        }));
        for wanted in [true, false, true] {
            awake.set(wanted);
        }
        until(|| *asked.lock().unwrap() == 2);
    }
}
