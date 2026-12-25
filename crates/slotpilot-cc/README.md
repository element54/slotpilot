# slotpilot-cc

The Circuit Connector interface: how SlotPilot talks to a track controller,
the device that reads the lap sensors and switches the track power. Write a
connector against it to use SlotPilot with another controller.

A connector opens the device and returns a `Connection`:

- `events`: a blocking `std::sync::mpsc::Receiver<TrackEvent>` with passes,
  cars leaving the sensor, passes of timing points between start/finish
  and start/finish (`Sector`, numbered from 1 in the direction of travel),
  passes through a speed trap of two sensors (`SpeedTrap`, with the times
  of both), cars reaching and leaving a refuel point apart
  from start/finish (`RefuelEnter`, `RefuelExit`: a refuel sensor becoming
  active and free again, or the entry and exit of a refuel zone), chaos
  buttons (`Chaos`, once per press), chaos switches (`ChaosSwitch`, on
  and off, plus every switch that is on when the connection is made),
  start buttons (`StartButton`, once per hold, after the hold time), the
  lanes' ready buttons (`Ready`, once per settled press), a
  key of the controller itself pressed at the track (`Key`, e.g. a
  digital system's start key) and the fuel a controller keeps itself
  (`FuelMode`, `Fuel` per car, `PitLane` when a car enters or leaves its
  pit lane; the service does not act on these yet), each
  stamped with the time it happened on the **controller's
  clock** (a `Timestamp`, 1 ms resolution).
  The channel ends when the device is lost; the service then pauses a
  running race (or only logs it, for a device the track profile lets
  warn) and opens the device again every few seconds.
- `controller`: an `Arc<dyn Controller>` with `now()` (the controller's
  clock, which stamps every race control command), `set_power` (track power
  per lane), `set_drive` (whether cars may drive, wait for the start
  lights or must stop, for controllers that stop all cars at once, e.g. a
  digital system), `set_lights` (start lights: the lamps lit on each type of
  start light: five-light start lights, a traffic light and a drag tree;
  a controller with start lights of its own instead begins them on
  `Drive::Countdown` and reports `StartLights`, `LightsOut` and `FalseStart`,
  the last without a lane if it cannot tell which car moved),
  `info` (firmware, inputs and outputs, and the `Features` the wiring
  gives: track power per lane, halting all cars, start lights, timing
  points, refuel points, chaos;
  race control shows only what the controller has), `io` (input and
  output levels for testing the wiring), `clock_sample` (see below;
  `None` by default) and `power_bypassed` (whether the track is fed past
  the relays, so that none can stop a car; `false` by default). It is called from
  several threads and must never block on the device.

A track may be wired to several devices, e.g. a controller with the lap
sensors and a relay board for the track power. The service opens a
connection to each, through its connector, with that device's wiring: every
lane of the track, with only the pins on that device (a lane may have no
start/finish sensor there). Track power, drive and start lights go to every
device, and each switches what is wired to it. The main device's clock is
the race clock; the others' times are put on it through the host's clock,
matched from the clock samples of both devices (below). Until a device's
clock is matched, or if it gives no samples, its events count as of their
arrival, so a device that may carry lap sensors should give samples. A connector may
also be for outputs alone, such as the LED start light in
`slotpilot-cc-adalight`: its events only end with the connection, and its
device is never the main one.

A controller that can be asked for its time helps to match its clock to
the host's: `clock_sample` hands out the narrowest `ClockSample` taken since
it was last called, each the host `Instant` just before a request, the
device time in the answer (a `Timestamp` on the clock of the events) and the
host `Instant` just after it. A connector takes one whenever it asks the
device anyway, at least about once a second, and keeps the best with a
`BestSample` (`offer` on its own thread, `take` in `clock_sample`).

Lanes count from 0; a lane is whatever the controller tells cars apart by
(the lane on an analog track, the car's id on a digital system). Events of
lanes the track profile does not have are ignored, so a connector may report
them. The controller clock never goes backwards during one connection: if the
device's timer can be reset or wraps around, the connector smooths it over.

Lap times come only from these timestamps, never from the host clock. Report
every pass; the race logic debounces with the track profile's minimum lap
time. Report a `Leave` after every `Pass`, at once if the device cannot tell
when the car moved on. The full rules are in the crate documentation
(`cargo doc -p slotpilot-cc --open`); the simulator in `slotpilot-cc-sim` is
the reference implementation.

## A minimal connector

This one reads a line protocol from anything readable, e.g. a serial port or
a TCP stream: `P <lane> <ms>` for a pass, `L <lane> <ms>` for leaving the
sensor, and `R <lane> <ms>` and `X <lane> <ms>` for a car reaching and
leaving its refuel sensor, with the device's own time in milliseconds. The device cannot be
asked for the time, so `now` adds the host time elapsed since the last
report to the last device time.

```rust
use std::io::BufRead;
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use slotpilot_cc::{Connection, Controller, ControllerInfo, Features, TrackEvent};
use slotpilot_core::Timestamp;

/// The controller clock between reports: the last device time and when it
/// arrived.
struct LineController {
    last: Mutex<(Duration, Instant)>,
}

impl Controller for LineController {
    fn now(&self) -> Timestamp {
        let (device, seen) = *self.last.lock().unwrap();
        Timestamp::from_duration(device + seen.elapsed())
    }
    fn info(&self) -> ControllerInfo {
        ControllerInfo {
            features: Features {
                refuel_points: true,
                ..Features::default()
            },
            ..ControllerInfo::default()
        }
    }
    // No relays, no start lights and no inputs to show: `set_power`,
    // `set_lights` and `io` keep their defaults. The device cannot be asked
    // for its time, so `clock_sample` keeps its default, `None`.
}

/// Opens a connection that reads `input` on a thread of its own.
pub fn open(input: impl BufRead + Send + 'static) -> Connection {
    let controller = Arc::new(LineController {
        last: Mutex::new((Duration::ZERO, Instant::now())),
    });
    let (sender, events) = mpsc::channel();
    let clock = controller.clone();
    std::thread::spawn(move || {
        // A read error or the end of the input ends the loop.
        for line in input.lines().map_while(Result::ok) {
            let mut parts = line.split_whitespace();
            let (Some(kind), Some(lane), Some(ms)) = (parts.next(), parts.next(), parts.next())
            else {
                continue;
            };
            let (Ok(lane), Ok(ms)) = (lane.parse::<usize>(), ms.parse::<u64>()) else {
                continue;
            };
            *clock.last.lock().unwrap() = (Duration::from_millis(ms), Instant::now());
            let at = Timestamp::from_millis(ms);
            let event = match kind {
                "P" => TrackEvent::Pass { lane, at },
                "L" => TrackEvent::Leave { lane, at },
                "R" => TrackEvent::RefuelEnter { lane, at },
                "X" => TrackEvent::RefuelExit { lane, at },
                _ => continue,
            };
            if sender.send(event).is_err() {
                break; // Nobody listens any more: the service dropped us.
            }
        }
        // `sender` is dropped here: `events` ends and the service sees the
        // connection as lost.
    });
    Connection { controller, events }
}

let connection = open(std::io::Cursor::new(
    "P 0 1500\nL 0 1620\nP 1 1700\nR 1 2900\nX 1 6100\n",
));
let events: Vec<TrackEvent> = connection.events.iter().collect();
assert_eq!(
    events,
    [
        TrackEvent::Pass { lane: 0, at: Timestamp::from_millis(1500) },
        TrackEvent::Leave { lane: 0, at: Timestamp::from_millis(1620) },
        TrackEvent::Pass { lane: 1, at: Timestamp::from_millis(1700) },
        TrackEvent::RefuelEnter { lane: 1, at: Timestamp::from_millis(2900) },
        TrackEvent::RefuelExit { lane: 1, at: Timestamp::from_millis(6100) },
    ]
);
assert!(connection.controller.now() >= Timestamp::from_millis(6100));
```

To let a track profile choose a new connector, the service maps a device's
`connection` in the track profile to it in `slotpilot-server`'s
`connector.rs`.

## License

MIT.
