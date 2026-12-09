//! Opens the legacy controller on a serial port and prints what it reports.
//!
//! ```sh
//! cargo run -p slotpilot-cc-legacy --example monitor -- /dev/ttyACM0
//! cargo run -p slotpilot-cc-legacy --example monitor -- COM3 --lanes 1,2 --chaos 3,4
//! ```
//!
//! Without a port, it lists the serial ports. Every input change is
//! printed with the inputs that changed, so the wiring can be found out by
//! triggering one sensor or button at a time. Passes, free sensors and
//! chaos buttons are printed for the inputs given with `--lanes` and
//! `--chaos`. Inputs count as active when low (pulled to ground); `--high`
//! makes them active when high. `--relays 3,4` switches lane power through
//! those outputs (high = on); while running, type a lane number (1, 2, …)
//! and Enter to toggle its power, or `a` / `o` and Enter for all on / off.

use std::io::BufRead;
use std::process::ExitCode;
use std::sync::Arc;
use std::thread;

use slotpilot_cc::{Controller, TrackEvent};
use slotpilot_cc_legacy::{
    Input, LaneConfig, LegacyConfig, LegacyEvent, Level, Output, due::LegacyController,
};

struct Args {
    port: String,
    lanes: Vec<u8>,
    chaos: Vec<u8>,
    relays: Vec<u8>,
    active: Level,
}

fn numbers(value: Option<String>) -> Result<Vec<u8>, String> {
    let value = value.ok_or("missing list of numbers")?;
    value
        .split(',')
        .map(|n| n.trim().parse().map_err(|_| format!("not a number: {n}")))
        .collect()
}

fn parse_args() -> Result<Option<Args>, String> {
    let mut args = std::env::args().skip(1);
    let Some(port) = args.next() else {
        return Ok(None);
    };
    let mut parsed = Args {
        port,
        lanes: Vec::new(),
        chaos: Vec::new(),
        relays: Vec::new(),
        active: Level::Low,
    };
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--lanes" => parsed.lanes = numbers(args.next())?,
            "--chaos" => parsed.chaos = numbers(args.next())?,
            "--relays" => parsed.relays = numbers(args.next())?,
            "--high" => parsed.active = Level::High,
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    if parsed.relays.len() > parsed.lanes.len() {
        return Err("more relays than lanes".into());
    }
    Ok(Some(parsed))
}

fn config(args: &Args) -> LegacyConfig {
    let input = |number| Input {
        number,
        active: args.active,
    };
    let lanes = args
        .lanes
        .iter()
        .enumerate()
        .map(|(i, sensor)| LaneConfig {
            sensor: input(*sensor),
            power: args.relays.get(i).map(|number| Output {
                number: *number,
                on: Level::High,
            }),
            refuel: None,
        })
        .collect();
    let mut config = LegacyConfig::new(lanes);
    config.chaos_buttons = args
        .chaos
        .iter()
        .map(|n| slotpilot_cc_legacy::ChaosButton {
            input: input(*n),
            lane: None,
            switch: false,
        })
        .collect();
    config
}

/// The input numbers whose bits differ between two input states.
fn changed_inputs(before: u64, after: u64) -> String {
    let changed = before ^ after;
    (0..64)
        .filter(|bit| changed >> bit & 1 == 1)
        .map(|bit| format!("{}={}", bit + 1, after >> bit & 1))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Toggles lane power from lines typed on standard input.
fn power_keys(controller: Arc<LegacyController>, lanes: usize) {
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { return };
        match line.trim() {
            "a" => controller.set_all_power(true),
            "o" => controller.set_all_power(false),
            key => match key.parse::<usize>() {
                Ok(n) if (1..=lanes).contains(&n) => {
                    let on = !controller.power(n - 1).unwrap_or(true);
                    match controller.set_power(n - 1, on) {
                        Ok(()) => println!("lane {n} power {}", if on { "on" } else { "off" }),
                        Err(e) => println!("lane {n}: {e:?}"),
                    }
                }
                _ => println!("type a lane number, a (all on) or o (all off)"),
            },
        }
    }
}

fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(Some(args)) => args,
        Ok(None) => {
            println!("usage: monitor <port> [--lanes 1,2] [--chaos 3,4] [--relays 3,4] [--high]");
            println!("serial ports:");
            for port in slotpilot_cc_legacy::due::available_ports() {
                println!("  {port}");
            }
            return ExitCode::SUCCESS;
        }
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    println!(
        "opening {} (the board restarts, this takes a few seconds)",
        args.port
    );
    let legacy = match slotpilot_cc_legacy::due::open(&args.port, config(&args)) {
        Ok(legacy) => legacy,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    let controller = legacy.controller.clone();
    println!(
        "board: {:?}, controller time {:?}",
        controller.board(),
        controller.now()
    );

    let lanes = args.lanes.len();
    let keys = controller.clone();
    thread::spawn(move || power_keys(keys, lanes));

    let initial = controller.inputs();
    println!("inputs {initial:016x}");
    let inputs = legacy.inputs;
    thread::spawn(move || {
        let mut previous = initial;
        for event in inputs {
            match event {
                LegacyEvent::InputsChanged { inputs, at } => {
                    let changed = changed_inputs(previous, inputs);
                    println!("{at:?}  inputs {inputs:016x}  changed: {changed}");
                    previous = inputs;
                }
                other => println!("{other:?}"),
            }
        }
    });

    for event in legacy.connection.events {
        match event {
            TrackEvent::Pass { lane, at } => println!("{at:?}  PASS lane {}", lane + 1),
            TrackEvent::Leave { lane, at } => println!("{at:?}  FREE lane {}", lane + 1),
            TrackEvent::Sector { lane, sector, at } => {
                println!("{at:?}  SECTOR {sector} lane {}", lane + 1);
            }
            // The legacy controllers have no start lights of their own.
            TrackEvent::StartLights { .. }
            | TrackEvent::LightsOut { .. }
            | TrackEvent::FalseStart { .. } => {}
            TrackEvent::RefuelEnter { lane, at } => println!("{at:?}  REFUEL IN lane {}", lane + 1),
            TrackEvent::RefuelExit { lane, at } => println!("{at:?}  REFUEL OUT lane {}", lane + 1),
            TrackEvent::Chaos {
                lane: Some(lane),
                at,
            } => println!("{at:?}  CHAOS lane {}", lane + 1),
            TrackEvent::Chaos { lane: None, at } => println!("{at:?}  CHAOS"),
            TrackEvent::ChaosSwitch { lane, on, at } => println!(
                "{at:?}  CHAOS SWITCH {}{}",
                if on { "ON" } else { "OFF" },
                lane.map(|lane| format!(" lane {}", lane + 1))
                    .unwrap_or_default()
            ),
        }
    }
    eprintln!("controller disconnected");
    ExitCode::FAILURE
}
