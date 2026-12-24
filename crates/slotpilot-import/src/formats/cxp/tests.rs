//! A made-up club in both formats. Everything in it is invented.

use std::path::Path;

use super::*;
use crate::model::*;
use crate::test_support::{Cell, Table, paradox_files, sqlite_file};
use crate::{Fit, Hint, Limits, LocalDateTime, Role, detect, read};

const TRACK: &str = "Höhenring";

/// The tables of the club, with ids that begin at `first_id`: they differ
/// between the formats.
struct Club {
    first_id: i64,
    tables: Vec<Table>,
}

fn text(text: &str) -> Cell {
    match text {
        "" => Cell::Nothing,
        text => Cell::Text(text.to_owned()),
    }
}

impl Club {
    fn new(first_id: i64) -> Self {
        let mut club = Self {
            first_id,
            tables: Vec::new(),
        };
        for (name, columns) in [
            (
                "DriverItems",
                "ID Driver FullName ShortName NameSprachausgabe",
            ),
            ("CarItems", "ID Car"),
            (
                "CourseItems",
                "ID Course CourseTyp CountOfSlots XMLData XMLDeviceList",
            ),
            ("Objects", "ID Typ Name XMLData"),
            ("StrafpunkteItems", "ID Name"),
            (
                "StRennResults",
                "ID MasterID RennArt Fahrer Fahrzeug Runden Gesamtzeit BesteRunde Platz RennStrecke Datum Uhrzeit",
            ),
            ("StRoundTime", "ID Driver"),
            ("StRennCounter", "ID Name"),
            (
                "EinzelRundenDef",
                "ID Datum Uhrzeit RennMode Course AnalogBahn",
            ),
            ("EinzelRunden", "ID DEF_ID Fahrer Runden Rundenzeit XMLData"),
        ] {
            club.tables.push(Table {
                name: name.to_owned(),
                columns: columns.split(' ').map(str::to_owned).collect(),
                rows: Vec::new(),
            });
        }
        club
    }

    /// The club with everything the tests look at.
    fn full(first_id: i64) -> Self {
        let mut club = Self::new(first_id);
        club.driver("Jürgen Öhm", "JÜR");
        club.driver("Zoë Größmann", "ZOE");
        club.driver("Team Blitz", "ZOE");
        club.driver("Training 1", "TRA");
        club.row("CarItems", vec![text("Möwe")]);
        club.track(TRACK, 1240, 2500);
        club.object(7, "Tank", "<items/>");
        club.object(0, "", "<items/>");
        club.object(4, "Drei", &format!("<items>{POINTS}</items>"));
        club.object(2, "Pokal", TEMPLATE);
        club.object(5, "Pokal", &series());
        club.row("StrafpunkteItems", vec![text("Frühstart")]);
        club.row("StRoundTime", vec![text("Zoë Größmann")]);

        // Practice, with the clock of each lap.
        let practice = club.session(1, "20200501", "235955", "t");
        for (number, time, clock) in [(1, 6000, "00:00:01.000"), (2, 5000, "00:00:06.000")] {
            let total = if number == 1 { 6000 } else { 11_000 };
            let clock = format!("Uhrzeit=\"{clock}\"");
            club.lap(practice, 1, "Training 1", number, time, total, &clock);
        }

        // Qualifying one after the other on lane 2; Jürgen never finished.
        let qualifying = club.session(2, "20200502", "195000", "q");
        club.stint(qualifying, 2, "Zoë Größmann", 1, 0, &[3900, 3800]);
        club.stint(qualifying, 2, "Jürgen Öhm", 1, 0, &[4100]);

        // A start aborted after a lap, then the first heat.
        let race = club.session(3, "20200502", "200000", "r");
        club.stint(race, 1, "Jürgen Öhm", 1, 0, &[4000]);
        club.stint(race, 2, "Zoë Größmann", 1, 0, &[4100]);
        // The first crossing of the line is no lap.
        club.lap(race, 1, "Jürgen Öhm", 0, 0, 300, "");
        club.stint(race, 1, "Jürgen Öhm", 1, 300, &[3500, 3400, 3600]);
        // The first lap was too short to be stored.
        club.stint(race, 2, "Zoë Größmann", 2, 700, &[3300, 3200]);
        // The last lap is there twice.
        club.lap(race, 2, "Zoë Größmann", 3, 3200, 7200, "");
        // One lap has no driver.
        club.stint(race, 3, "Team Blitz", 1, 0, &[3700]);
        club.lap(race, 3, "", 2, 3800, 7500, "");
        club.stint(race, 3, "Team Blitz", 3, 7500, &[3900]);
        club.results(
            1,
            "20200502",
            "200100",
            &[
                (3, "Zoë Größmann", 2, 7700, 3800, 1),
                (4, "Jürgen Öhm", 3, 10_800, 3400, 1),
                (4, "Team Blitz", 3, 11_400, 3700, 2),
                (4, "Zoë Größmann", 3, 7200, 700, 3),
            ],
        );
        // The second heat ended after midnight; its laps are lost.
        club.results(
            2,
            "20200503",
            "000100",
            &[
                (4, "Zoë Größmann", 90, 400_000, 3300, 1),
                (4, "Gast Ümit", 88, 401_000, 3500, 2),
            ],
        );
        // A race nobody drove.
        club.results(3, "20200504", "120000", &[]);
        // Laps whose session is gone.
        club.stint(first_id + 77, 1, "Training 1", 1, 0, &[5000, 4000, 4100]);
        club
    }

    fn row(&mut self, table: &str, cells: Vec<Cell>) {
        let first_id = self.first_id;
        let table = self.table(table);
        let id = first_id + i64::try_from(table.rows.len()).unwrap();
        table.rows.push([vec![Cell::Int(id)], cells].concat());
    }

    fn table(&mut self, name: &str) -> &mut Table {
        self.tables.iter_mut().find(|t| t.name == name).unwrap()
    }

    fn driver(&mut self, name: &str, short: &str) {
        let cells = vec![text(name), text(name), text(short), text("")];
        self.row("DriverItems", cells);
    }

    fn track(&mut self, name: &str, length: u32, minimum: u32) {
        let sizes =
            format!("<items><Len>{length}</Len><SecurityTime>{minimum}</SecurityTime></items>");
        let wiring = "<Box><Eingang Nr=\"4\" Slot=\"2\" Invertieren=\"true\" StartZiel=\"1\" TankenEinfahrt=\"0\">Aktiv</Eingang>\
            <Eingang Nr=\"8\" Slot=\"0\" StartZiel=\"1\" TankenAusfahrt=\"1\">Aktiv</Eingang>\
            <Ausgang Nr=\"6\" Slot=\"3\" dig=\"17\" Aktiv=\"true\" Invertierung=\"false\">Aktiv</Ausgang>\
            <Ausgang Nr=\"7\" Slot=\"0\" dig=\"18\" Aktiv=\"false\">Aktiv</Ausgang></Box>";
        let blobs = [sizes, wiring.to_owned()].map(Cell::Blob);
        let cells = vec![text(name), Cell::Int(0), Cell::Int(3)];
        self.row("CourseItems", [cells, blobs.into()].concat());
    }

    fn object(&mut self, kind: i64, name: &str, xml: &str) {
        let xml = format!("<?xml version=\"1.0\" encoding=\"iso-8859-1\"?>\r\n{xml}\r\n");
        self.row(
            "Objects",
            vec![Cell::Int(kind), text(name), Cell::Blob(xml)],
        );
    }

    fn session(&mut self, number: i64, date: &str, time: &str, mode: &str) -> i64 {
        let id = self.first_id + number;
        let table = self.table("EinzelRundenDef");
        table.rows.push(vec![
            Cell::Int(id),
            Cell::Date(date.to_owned()),
            Cell::Time(time.to_owned()),
            text(mode),
            text(TRACK),
            Cell::Int(1),
        ]);
        id
    }

    #[expect(clippy::too_many_arguments)]
    fn lap(
        &mut self,
        session: i64,
        lane: u32,
        name: &str,
        number: i64,
        ms: i64,
        total: i64,
        more: &str,
    ) {
        let xml = format!(
            "<?xml version=\"1.0\" encoding=\"iso-8859-1\"?>\r\n<xml>\r\n  <data RundeTankLeer=\"false\" \
             Fahrzeug=\"Möwe\" Slot=\"{lane}\" Position=\"1\" GesamtZeit=\"{total}\" {more}></data>\r\n</xml>"
        );
        let numbers = [session, number, ms].map(Cell::Int);
        let [session, number, ms] = numbers;
        self.row(
            "EinzelRunden",
            vec![session, text(name), number, ms, Cell::Blob(xml)],
        );
    }

    /// Laps in a row from number `first` on, `before` ms after the start.
    fn stint(
        &mut self,
        session: i64,
        lane: u32,
        name: &str,
        first: i64,
        before: i64,
        laps: &[i64],
    ) {
        let mut total = before;
        for (number, &ms) in (first..).zip(laps) {
            total += ms;
            self.lap(session, lane, name, number, ms, total, "");
        }
    }

    /// A race with its lines: kind, driver, laps, total, best lap, place.
    fn results(
        &mut self,
        race: i64,
        date: &str,
        time: &str,
        lines: &[(i64, &str, i64, i64, i64, i64)],
    ) {
        let race = Cell::Int(self.first_id + race);
        let at = [
            text(TRACK),
            Cell::Date(date.to_owned()),
            Cell::Time(time.to_owned()),
        ];
        for &(kind, name, laps, total, best, place) in lines {
            let start = vec![race.clone(), Cell::Int(kind), text(name), text("Möwe")];
            let numbers = [laps, total, best, place].map(Cell::Int);
            self.row(
                "StRennResults",
                [start, numbers.into(), at.clone().into()].concat(),
            );
        }
        let nothing = vec![Cell::Nothing; 6];
        let head = [vec![race, Cell::Int(-1)], nothing, at.into()].concat();
        self.row("StRennResults", head);
    }

    fn drop_table(&mut self, name: &str) {
        self.tables.retain(|table| table.name != name);
    }

    fn drop_column(&mut self, table: &str, column: &str) {
        let table = self.table(table);
        let at = table.columns.iter().position(|c| c == column).unwrap();
        table.columns.remove(at);
        for row in &mut table.rows {
            row.remove(at);
        }
    }

    fn sqlite(&self) -> Files {
        let dir = tempfile::tempdir().unwrap();
        let statistics = |table: &&Table| {
            table.name.starts_with("St") && table.name != "StrafpunkteItems"
                || table.name.starts_with("Einzel")
        };
        let (second, first): (Vec<&Table>, Vec<&Table>) = self.tables.iter().partition(statistics);
        let mut files = Files::default();
        for (name, tables) in [("cpv2stamm", first), ("cpv2statistik", second)] {
            let path = dir.path().join(name);
            sqlite_file(&path, &tables);
            files
                .0
                .push((format!("Data/{name}"), std::fs::read(path).unwrap()));
        }
        files
    }

    fn paradox(&self) -> Files {
        let mut files = Files::default();
        for table in &self.tables {
            let (rows, texts) = paradox_files(table);
            files.0.push((format!("Old/{}.DB", table.name), rows));
            files.0.push((format!("Old/{}.MB", table.name), texts));
        }
        files
    }
}

#[derive(Default, Clone)]
struct Files(Vec<(String, Vec<u8>)>);

impl Files {
    fn source(&self, dir: &Path) -> Source {
        let mut source = Source::new(dir, Limits::default());
        for (name, data) in &self.0 {
            source.add(name, &data[..]).unwrap();
        }
        source
    }

    fn try_read(&self, id: &str) -> Result<Model, ImportError> {
        let dir = tempfile::tempdir().unwrap();
        read(id, &self.source(dir.path()))
    }

    fn fits(&self) -> Vec<Fit> {
        let dir = tempfile::tempdir().unwrap();
        detect(&self.source(dir.path()))
    }

    fn without(mut self, name: &str) -> Self {
        self.0.retain(|(file, _)| !file.ends_with(name));
        self
    }
}

fn from_sqlite(club: &Club) -> Model {
    club.sqlite().try_read(SQLITE.id).unwrap()
}

fn from_paradox(club: &Club) -> Model {
    club.paradox().try_read(PARADOX.id).unwrap()
}

const POINTS: &str = "<PunkteTabelle><Platz Punkte=\"10\">1</Platz><Platz Punkte=\"6\">2</Platz>\
    <Punkteberechnung>0</Punkteberechnung><ZpPoleQuali>1</ZpPoleQuali></PunkteTabelle>";

const TEMPLATE: &str = "<items><RennbahnName>Höhenring</RennbahnName><AktiveSlots Slot1=\"1\" Slot2=\"2\"/>\
    <PunkteTabelle><Platz Punkte=\"3\">1</Platz></PunkteTabelle>\
    <Rennen rbRennenZeit=\"false\" ZeitAuswertungedRennRunden=\"25\" rbRennenTeilStrecke=\"true\" \
    TeilStreckeAuswertungedRennZeit=\"10\" TeilStreckeAuswertungrbZeitMin=\"true\"/>\
    <Fahrer F1=\"Zoë Größmann\" F2=\"\" F10=\"Jürgen Öhm\">3</Fahrer>\
    <QualiModus>2</QualiModus><QualiRunden>4</QualiRunden>\
    <QualiAufEinerSpur>true</QualiAufEinerSpur><QualiSpur>2</QualiSpur></items>";

/// Two heats with their races, one nobody has a race for and one planned.
fn series() -> String {
    let mut rows = String::new();
    for (heat, lane, name, laps, total, best) in [
        (1, 1, "Jürgen Öhm", 3, 10_800, 3400),
        (1, 2, "Zoë Größmann", 3, 7200, 700),
        (1, 3, "Team Blitz", 3, 11_400, 3700),
        // Race control took two laps away here.
        (2, 1, "Zoë Größmann", 88, 400_000, 3300),
        (2, 3, "Gast Ümit", 88, 401_000, 3500),
        (3, 1, "Team Blitz", 70, 390_000, 3600),
        (4, 1, "Jürgen Öhm", 0, 0, 0),
    ] {
        rows += &format!(
            "<RennNummer RennNummerAktuell=\"{heat}\" Gruppe=\"1\" Slot=\"{lane}\" FahrerName=\"{name}\" \
             FahrzeugName=\"Möwe\" Gefahren=\"{}\" Restzeit=\"0\" Gesamtzeit=\"{total}\" Runden=\"{laps}\" \
             SchnellsteRunde=\"{best}\" Platz=\"0\">{heat}</RennNummer>",
            heat < 3
        );
    }
    format!(
        "<items><Durchgang Renntag=\"02.05.2020\" CourseTyp=\"0\">{rows}\
         <ErgebnisSet FahrerName=\"Zoë Größmann\" Runden=\"91\" RestZeit=\"407200\" Platz=\"1\" Punkte=\"10\"/>\
         </Durchgang><Durchgang Renntag=\"nie\"/></items>"
    )
}

fn at(date: &str, time: &str) -> LocalDateTime {
    let date = LocalDate::from_digits(date).unwrap();
    LocalDateTime::new(date, crate::time::time_from_digits(time).unwrap()).unwrap()
}

fn count(model: &Model, what: WarningKind) -> u32 {
    let of = model.warnings.iter().filter(|w| w.what == what);
    of.map(|w| w.count).sum()
}

fn entry<'a>(race: &'a Race, kind: RunKind, name: &str) -> &'a Entry {
    let is = |e: &&Entry| e.kind == kind && e.name.as_deref() == Some(name);
    race.entries.iter().find(is).unwrap()
}

fn numbers(stint: &Stint) -> Vec<u32> {
    stint.laps.iter().map(|lap| lap.number).collect()
}

#[test]
fn both_formats_give_the_same_whatever_their_ids() {
    let model = from_sqlite(&Club::full(1));
    assert_eq!(model, from_paradox(&Club::full(5000)));
    assert_eq!(model.shared_keys(), 0);
}

#[test]
fn names_cars_and_tracks_come_with_what_they_were_used_for() {
    let model = from_sqlite(&Club::full(1));
    let names: Vec<_> = model
        .names
        .iter()
        .map(|n| (n.name.as_str(), n.listed))
        .collect();
    assert_eq!(
        names,
        [
            ("Jürgen Öhm", true),
            ("Zoë Größmann", true),
            ("Team Blitz", true),
            ("Training 1", true),
            ("Gast Ümit", false),
        ]
    );
    let zoe = model.name("Zoë Größmann").unwrap();
    assert_eq!((zoe.starts, zoe.laps), (2, 5));
    assert_eq!(
        zoe.days,
        Some((
            at("20200502", "000000").date(),
            at("20200503", "000000").date()
        ))
    );
    assert_eq!(zoe.short_name.as_deref(), Some("ZOE"));
    assert_eq!(zoe.spoken_name, None);
    let role = |name| model.name(name).unwrap().suggestion.clone();
    assert_eq!(role("Team Blitz").role, Role::Team);
    assert_eq!(role("Training 1").role, Role::LeaveOut);
    assert_eq!(role("Gast Ümit").hints, [Hint::NotListed]);

    assert_eq!(model.cars.len(), 1);
    let [track] = &model.tracks[..] else {
        panic!("one track")
    };
    assert_eq!(track.lap_length_mm, Some(12_400));
    assert_eq!(track.min_lap_ms, Some(2500));
    assert_eq!(
        (track.kind, track.lanes),
        (Some(TrackKind::Analog), Some(3))
    );
    assert_eq!((track.races, track.laps), (2, 15));
    let input = |number, lane, inverted, use_| Input {
        number,
        lane,
        inverted,
        use_,
    };
    assert_eq!(
        track.inputs,
        [
            input(4, Some(2), true, InputUse::StartFinish),
            input(8, None, false, InputUse::Other),
        ]
    );
    assert_eq!(
        track.outputs,
        [Output {
            number: 6,
            lane: Some(3),
            inverted: false,
            code: 17
        }]
    );
}

#[test]
fn templates_and_points_tables_are_read() {
    let model = from_sqlite(&Club::full(1));
    let template = &model.templates[0];
    assert_eq!(template.track.as_deref(), Some(TRACK));
    assert_eq!(template.lanes, [1, 2]);
    // The limit that is not chosen does not count.
    assert_eq!(
        template.end,
        HeatEnd {
            laps: None,
            time_ms: Some(600_000)
        }
    );
    assert!(template.part_laps);
    assert_eq!(
        template.qualifying,
        Some(Qualifying {
            laps: 4,
            lane: Some(2)
        })
    );
    assert_eq!(template.drivers, ["Zoë Größmann", "Jürgen Öhm"]);
    let table = &model.points_tables[0];
    assert_eq!(table.name, "Drei");
    assert_eq!(
        table.points,
        Points {
            places: vec![10, 6],
            fastest_lap: 0,
            pole: 1
        }
    );
}

#[test]
fn laps_find_their_result_and_others_stay_without() {
    let model = from_sqlite(&Club::full(1));
    let [first, second] = &model.races[..] else {
        panic!("two races")
    };
    assert_eq!(first.ended_at, at("20200502", "200100"));
    assert_eq!(first.start_is, StartIs::Estimated);
    assert_eq!(first.started_at.ms_since(first.ended_at), -11_400);

    let jurgen = entry(first, RunKind::Race, "Jürgen Öhm");
    let stint = jurgen.stint.as_ref().unwrap();
    assert_eq!(jurgen.lane, Some(1));
    assert_eq!(stint.crossed_start_ms, Some(300));
    assert_eq!(numbers(stint), [1, 2, 3]);
    // A lap missing at the beginning is not made up.
    let zoe = entry(first, RunKind::Race, "Zoë Größmann");
    assert_eq!(numbers(zoe.stint.as_ref().unwrap()), [2, 3]);
    let team = entry(first, RunKind::Race, "Team Blitz");
    assert_eq!(numbers(team.stint.as_ref().unwrap()), [1, 2, 3]);
    let qualified = entry(first, RunKind::Qualifying, "Zoë Größmann");
    assert_eq!(qualified.stint.as_ref().unwrap().laps.len(), 2);
    assert!(second.entries.iter().all(|e| e.stint.is_none()));

    let left: Vec<_> = model
        .sessions
        .iter()
        .map(|s| (s.kind, s.stints.len(), s.started_at.is_some()))
        .collect();
    assert_eq!(
        left,
        [
            (Some(RunKind::Practice), 1, true),
            (Some(RunKind::Qualifying), 1, true),
            // The aborted start.
            (Some(RunKind::Race), 2, true),
            (None, 1, false),
        ]
    );
    // Practice went on over midnight.
    let ends: Vec<_> = model.sessions[0].stints[0]
        .laps
        .iter()
        .map(|lap| lap.ended_at.unwrap())
        .collect();
    assert_eq!(ends, [at("20200502", "000001"), at("20200502", "000006")]);
    assert_eq!(count(&model, WarningKind::RowsTwice), 1);
    assert_eq!(count(&model, WarningKind::LapsWithoutName), 1);
    assert_eq!(count(&model, WarningKind::LapsWithoutResult), 3);
    assert_eq!(count(&model, WarningKind::LapsWithoutSession), 3);
    assert_eq!(count(&model, WarningKind::RacesEmpty), 1);
}

#[test]
fn heats_of_a_race_day_find_their_races() {
    let model = from_sqlite(&Club::full(1));
    let [day] = &model.groups[0].days[..] else {
        panic!("one day")
    };
    let races: Vec<_> = day.heats.iter().map(|heat| heat.race.as_ref()).collect();
    let keys: Vec<_> = model.races.iter().map(|race| Some(&race.key)).collect();
    assert_eq!(races, [keys[0], keys[1], None, None]);
    assert!(day.heats[3].entries[0].result.is_none());
    let finished = |heat: usize| day.heats[heat].entries[0].result.unwrap().finished;
    assert!(finished(1) && !finished(2));
    let guest = entry(&model.races[1], RunKind::Race, "Gast Ümit");
    assert_eq!((guest.lane, guest.corrected_laps), (Some(3), None));
    let zoe = entry(&model.races[1], RunKind::Race, "Zoë Größmann");
    assert_eq!(
        (zoe.lane, zoe.laps, zoe.corrected_laps),
        (Some(1), 90, Some(88))
    );
    assert_eq!(day.standings.len(), 1);
    assert_eq!(count(&model, WarningKind::HeatsWithoutRace), 1);
    assert_eq!(count(&model, WarningKind::LapsCorrected), 1);
    assert_eq!(count(&model, WarningKind::DetailsUnreadable), 1);
}

#[test]
fn laps_with_a_clock_say_when_the_race_began() {
    let mut club = Club::new(1);
    let session = club.session(1, "20200502", "200000", "r");
    let clock = "Uhrzeit=\"20:01:10.000\"";
    club.lap(session, 1, "Zoë Größmann", 1, 4000, 4000, clock);
    club.results(
        1,
        "20200502",
        "200120",
        &[(4, "Zoë Größmann", 1, 4000, 4000, 1)],
    );
    let model = from_sqlite(&club);
    assert_eq!(model.races[0].start_is, StartIs::Measured);
    assert_eq!(model.races[0].started_at, at("20200502", "200106"));
}

#[test]
fn laps_that_fit_two_results_are_given_to_none() {
    let mut club = Club::new(1);
    let line = (4, "Zoë Größmann", 2, 8000, 3900, 1);
    let session = club.session(1, "20200502", "200000", "r");
    club.stint(session, 1, "Zoë Größmann", 1, 0, &[4100, 3900]);
    club.results(1, "20200502", "200100", &[line]);
    club.results(2, "20200502", "210100", &[line]);
    let model = from_sqlite(&club);
    assert!(
        model
            .races
            .iter()
            .all(|race| race.entries[0].stint.is_none())
    );
    assert_eq!(model.sessions[0].stints.len(), 1);
    assert_eq!(count(&model, WarningKind::LapsAmbiguous), 1);
    // The races are alike, but at other times: two races.
    assert_eq!(model.shared_keys(), 0);
}

#[test]
fn a_heat_begun_anew_is_no_longer_the_same_stint() {
    let mut club = Club::new(1);
    let session = club.session(1, "20200502", "200000", "r");
    club.stint(session, 1, "Zoë Größmann", 1, 0, &[4000]);
    // Lap 1 of the new start was not stored; the time shows it is another.
    club.stint(session, 1, "Zoë Größmann", 2, 600, &[3300, 3200]);
    let model = from_sqlite(&club);
    let stints: Vec<_> = model.sessions[0].stints.iter().map(numbers).collect();
    assert_eq!(stints, [vec![1], vec![2, 3]]);
}

#[test]
fn on_a_digital_track_the_number_is_the_cars() {
    let mut club = Club::full(1);
    club.table("EinzelRundenDef").rows[0][5] = Cell::Int(0);
    let model = from_sqlite(&club);
    assert_eq!(model.sessions[0].stints[0].slot, Slot::Car(1));
    // Without a word in the session the track decides.
    club.drop_column("EinzelRundenDef", "AnalogBahn");
    let model = from_sqlite(&club);
    assert_eq!(model.sessions[0].stints[0].slot, Slot::Lane(1));
    club.drop_table("CourseItems");
    let model = from_sqlite(&club);
    assert_eq!(model.sessions[0].stints[0].slot, Slot::Unclear(1));
    assert_eq!(count(&model, WarningKind::TableMissing), 1);
}

#[test]
fn a_later_export_has_the_keys_of_the_earlier() {
    let earlier = from_paradox(&Club::full(1));
    let mut club = Club::full(300);
    club.driver("Neu Er", "NEU");
    let session = club.session(9, "20210101", "120000", "t");
    club.stint(session, 1, "Neu Er", 1, 0, &[4000, 4100]);
    club.results(
        9,
        "20210102",
        "120000",
        &[(4, "Neu Er", 5, 20_000, 3900, 1)],
    );
    // The track was measured anew.
    club.tables[2].rows.clear();
    club.track(TRACK, 1250, 2600);
    let later = from_sqlite(&club);
    let keys: BTreeSet<_> = later.keys().collect();
    assert!(earlier.keys().all(|key| keys.contains(&key)));
    assert_eq!(later.shared_keys(), 0);
}

#[test]
fn a_stint_that_lost_its_session_is_known_by_its_laps() {
    let mut whole = Club::new(1);
    let laps = [4000, 4100, 4200, 4300, 4400, 4500, 4600, 4700, 4800, 4900];
    let session = whole.session(1, "20200502", "200000", "t");
    whole.stint(session, 1, "Zoë Größmann", 1, 0, &laps);
    let mut purged = Club::new(50);
    purged.stint(3, 1, "Zoë Größmann", 1, 0, &laps[..9]);
    let (whole, purged) = (from_paradox(&whole), from_sqlite(&purged));
    let (whole, purged) = (&whole.sessions[0].stints[0], &purged.sessions[0].stints[0]);
    assert_ne!(whole.key, purged.key);
    assert!(whole.is_same_as(purged) && purged.is_same_as(whole));
    let mut other = purged.clone();
    other.laps[8].time_ms += 1;
    assert!(!whole.is_same_as(&other));
}

#[test]
fn missing_tables_columns_and_files_leave_the_rest() {
    let mut club = Club::full(1);
    club.drop_table("DriverItems");
    club.drop_table("EinzelRundenDef");
    club.drop_column("StRennResults", "BesteRunde");
    club.drop_column("StRennResults", "Fahrzeug");
    let model = from_sqlite(&club);
    assert_eq!(count(&model, WarningKind::TableMissing), 2);
    assert_eq!(model.races.len(), 2);
    assert!(model.names.iter().all(|name| !name.listed));
    assert!(model.races[0].entries[0].best_ms.is_none());

    let files = Club::full(1).sqlite().without("cpv2stamm");
    let model = files.try_read(SQLITE.id).unwrap();
    assert_eq!(model.races.len(), 2);
    assert_eq!(files.fits()[0].missing, ["cpv2stamm"]);
    assert_eq!(model.warnings[0].what, WarningKind::FileMissing);

    // Without the long texts neither lanes nor times driven are known, so
    // nothing can be matched.
    let files = Club::full(1).paradox().without("EinzelRunden.MB");
    let model = files.try_read(PARADOX.id).unwrap();
    assert_eq!(model.warnings[0].place.as_deref(), Some("EinzelRunden.MB"));
    assert!(
        model
            .races
            .iter()
            .all(|r| r.entries.iter().all(|e| e.stint.is_none()))
    );
    assert!(count(&model, WarningKind::DetailsUnreadable) > 10);
}

#[test]
fn a_source_says_which_formats_it_fits() {
    let ids = |files: &Files| files.fits().iter().map(|f| f.format.id).collect::<Vec<_>>();
    let club = Club::full(1);
    let (new, old) = (club.sqlite(), club.paradox());
    let both = Files([new.0.clone(), old.0.clone()].concat());
    assert_eq!(ids(&new), [SQLITE.id]);
    assert_eq!(ids(&old), [PARADOX.id]);
    assert_eq!(ids(&both), [SQLITE.id, PARADOX.id]);
    assert_eq!(both.try_read(PARADOX.id).unwrap().races.len(), 2);
    // Named like it is not enough.
    let named = Files(vec![(
        "cpv2stamm".to_owned(),
        b"no database at all".to_vec(),
    )]);
    assert!(ids(&named).is_empty());
    assert!(matches!(
        named.try_read(SQLITE.id),
        Err(ImportError::Damaged { .. })
    ));
    assert!(matches!(
        new.try_read(PARADOX.id),
        Err(ImportError::FilesMissing)
    ));
    assert!(matches!(
        new.try_read("other"),
        Err(ImportError::UnknownFormat)
    ));
    // A second copy in another folder, as of a backup.
    let copy = new
        .0
        .iter()
        .map(|(name, data)| (format!("Backup/{name}"), data.clone()));
    let twice = Files(new.0.iter().cloned().chain(copy).collect());
    assert!(matches!(
        twice.try_read(SQLITE.id),
        Err(ImportError::SeveralCopies)
    ));
}

#[test]
fn a_database_in_the_middle_of_a_change_is_refused() {
    let mut files = Club::full(1).sqlite();
    let journal = "Data/cpv2statistik-journal".to_owned();
    files.0.push((journal.clone(), vec![0; 512]));
    assert!(files.try_read(SQLITE.id).is_ok());
    files.0.pop();
    files
        .0
        .push((journal, b"\xd9\xd5\x05\xf9\x20\xa1\x63\xd7rest".to_vec()));
    assert!(matches!(
        files.try_read(SQLITE.id),
        Err(ImportError::StillInUse { .. })
    ));
}

#[test]
fn a_view_in_place_of_a_table_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cpv2stamm");
    rusqlite::Connection::open(&path)
        .unwrap()
        .execute_batch("CREATE VIEW DriverItems AS SELECT 'x' AS Driver")
        .unwrap();
    let files = Files(vec![("cpv2stamm".to_owned(), std::fs::read(path).unwrap())]);
    assert!(matches!(
        files.try_read(SQLITE.id),
        Err(ImportError::Damaged { .. })
    ));
}

#[test]
fn damaged_files_never_panic_or_share_keys() {
    let club = Club::full(1);
    for (files, id, step) in [
        (club.sqlite(), SQLITE.id, 389),
        (club.paradox(), PARADOX.id, 211),
    ] {
        for file in 0..files.0.len() {
            for at in (0..files.0[file].1.len()).step_by(step) {
                let mut bad = files.clone();
                bad.0[file].1[at] ^= 0x15;
                if let Ok(model) = bad.try_read(id) {
                    assert_eq!(model.shared_keys(), 0, "{} at {at}", files.0[file].0);
                }
            }
        }
    }
}
