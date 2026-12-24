//! Looks at a source by hand: what a format reads from it, in numbers.
//!
//! ```sh
//! cargo run --release -p slotpilot-import --example look -- <folder, ZIP or file>... [--format <id>] [--names]
//! ```
//!
//! Without `--format` it reads with every format the files fit and, if there
//! are several, says how much they share. `--names` also lists the names
//! with what is suggested for them.

use std::collections::{BTreeMap, HashSet};
use std::error::Error;
use std::fs::File;
use std::path::PathBuf;
use std::time::Instant;

use slotpilot_import::{Limits, Model, RunKind, Source, StartIs, detect, format, read};

fn main() -> Result<(), Box<dyn Error>> {
    let mut paths = Vec::new();
    let mut only = None;
    let mut names = false;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--format" => only = Some(args.next().ok_or("--format needs an id")?),
            "--names" => names = true,
            _ => paths.push(PathBuf::from(arg)),
        }
    }
    if paths.is_empty() {
        return Err("give a folder, a ZIP archive or files".into());
    }
    let dir = tempfile::tempdir()?;
    let mut source = Source::new(dir.path(), Limits::default());
    let start = Instant::now();
    for path in &paths {
        let zip = path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("zip"));
        if path.is_dir() {
            source.add_folder(path)?;
        } else if zip {
            source.add_zip(File::open(path)?)?;
        } else {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            source.add(&name, File::open(path)?)?;
        }
    }
    println!("taken in: {:?}", start.elapsed());
    let mut ids = Vec::new();
    for fit in detect(&source) {
        println!("fits {}, missing {:?}", fit.format.id, fit.missing);
        ids.push(fit.format.id);
    }
    if let Some(id) = &only {
        ids = vec![format(id).ok_or("no such format")?.id];
    }
    let mut models = Vec::new();
    for id in ids {
        let start = Instant::now();
        let model = read(id, &source)?;
        println!("\n== {id}, read in {:?}", start.elapsed());
        show(&model, names);
        models.push(model);
    }
    if let [a, b] = &models[..] {
        compare(a, b);
    }
    Ok(())
}

fn show(model: &Model, names: bool) {
    let listed = model.names.iter().filter(|n| n.listed).count();
    println!("names: {} ({listed} listed)", model.names.len());
    let mut roles = BTreeMap::new();
    for name in &model.names {
        *roles
            .entry(format!("{:?}", name.suggestion.role))
            .or_insert(0) += 1;
    }
    println!("  suggested: {roles:?}");
    println!("cars: {}", model.cars.len());
    let used = model.tracks.iter().filter(|t| t.races + t.laps > 0).count();
    println!("tracks: {} ({used} used)", model.tracks.len());
    println!("templates: {}", model.templates.len());
    println!("points tables: {}", model.points_tables.len());
    let entries = || model.races.iter().flat_map(|race| &race.entries);
    let count = |kind| entries().filter(|e| e.kind == kind).count();
    let measured = model
        .races
        .iter()
        .filter(|r| r.start_is == StartIs::Measured);
    println!(
        "races: {} from {} to {}; starts measured: {}",
        model.races.len(),
        model
            .races
            .first()
            .map_or(String::new(), |r| r.ended_at.to_string()),
        model
            .races
            .last()
            .map_or(String::new(), |r| r.ended_at.to_string()),
        measured.count(),
    );
    println!(
        "  entries: {} race, {} qualifying, {} practice; {} with a lane, {} with laps",
        count(RunKind::Race),
        count(RunKind::Qualifying),
        count(RunKind::Practice),
        entries().filter(|e| e.lane.is_some()).count(),
        entries().filter(|e| e.stint.is_some()).count(),
    );
    let of_races = entries().filter_map(|e| e.stint.as_ref());
    println!(
        "laps of results: {}",
        of_races.map(|s| s.laps.len()).sum::<usize>()
    );
    let mut without = BTreeMap::new();
    for session in &model.sessions {
        let laps: usize = session.stints.iter().map(|s| s.laps.len()).sum();
        let of = without.entry(session.kind).or_insert((0, 0, 0));
        *of = (of.0 + 1, of.1 + session.stints.len(), of.2 + laps);
    }
    for (kind, (sessions, stints, laps)) in without {
        println!("laps without a result, {kind:?}: {laps} in {stints} stints, {sessions} sessions");
    }
    let days = || model.groups.iter().flat_map(|group| &group.days);
    let heats = || days().flat_map(|day| &day.heats);
    println!(
        "groups: {}, days: {}, heats: {} ({} driven, {} with their race), results in them: {}",
        model.groups.len(),
        days().count(),
        heats().count(),
        heats()
            .filter(|h| h.entries.iter().any(|e| e.result.is_some()))
            .count(),
        heats().filter(|h| h.race.is_some()).count(),
        heats()
            .flat_map(|h| &h.entries)
            .filter(|e| e.result.is_some())
            .count(),
    );
    println!(
        "not taken: {:?}",
        model
            .not_taken
            .iter()
            .map(|n| (n.what, n.count))
            .collect::<Vec<_>>()
    );
    for warning in &model.warnings {
        let place = warning.place.as_deref().unwrap_or("-");
        println!("warning {:?} ({place}): {}", warning.what, warning.count);
    }
    println!(
        "keys: {}, shared by two objects: {}",
        model.keys().count(),
        model.shared_keys()
    );
    if names {
        for name in &model.names {
            let days = name
                .days
                .map_or(String::new(), |(a, b)| format!("{a} to {b}"));
            println!(
                "  {}: {:?}, {} starts, {} laps, {days}",
                name.name, name.suggestion, name.starts, name.laps
            );
        }
    }
}

fn compare(a: &Model, b: &Model) {
    println!("\n== in both");
    let keys: HashSet<_> = a.keys().collect();
    let mut both = BTreeMap::new();
    for (what, _) in b.keys().filter(|key| keys.contains(key)) {
        *both.entry(what).or_insert(0) += 1;
    }
    println!("same keys: {both:?}");
    let (mut stints, mut laps) = (0, 0);
    for stint in a.stints() {
        if let Some(same) = b.stints().find(|other| stint.is_same_as(other)) {
            stints += 1;
            laps += stint.laps.len().min(same.laps.len());
        }
    }
    println!("same stints by their laps: {stints} with {laps} laps");
}
