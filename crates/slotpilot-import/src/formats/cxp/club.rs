//! A made-up club in both formats, for tests here and of whoever uses this
//! crate. Everything in it is invented.

use crate::test_support::{Cell, Table, paradox_files, sqlite_file};

pub const TRACK: &str = "Höhenring";

/// The tables of the club, with ids that begin at `first_id`: they differ
/// between the formats.
pub struct Club {
    pub first_id: i64,
    pub tables: Vec<Table>,
}

pub fn text(text: &str) -> Cell {
    match text {
        "" => Cell::Nothing,
        text => Cell::Text(text.to_owned()),
    }
}

impl Club {
    pub fn new(first_id: i64) -> Self {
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
    pub fn full(first_id: i64) -> Self {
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

    pub fn row(&mut self, table: &str, cells: Vec<Cell>) {
        let first_id = self.first_id;
        let table = self.table(table);
        let id = first_id + i64::try_from(table.rows.len()).unwrap();
        table.rows.push([vec![Cell::Int(id)], cells].concat());
    }

    pub fn table(&mut self, name: &str) -> &mut Table {
        self.tables.iter_mut().find(|t| t.name == name).unwrap()
    }

    pub fn driver(&mut self, name: &str, short: &str) {
        let cells = vec![text(name), text(name), text(short), text("")];
        self.row("DriverItems", cells);
    }

    pub fn track(&mut self, name: &str, length: u32, minimum: u32) {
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

    pub fn object(&mut self, kind: i64, name: &str, xml: &str) {
        let xml = format!("<?xml version=\"1.0\" encoding=\"iso-8859-1\"?>\r\n{xml}\r\n");
        self.row(
            "Objects",
            vec![Cell::Int(kind), text(name), Cell::Blob(xml)],
        );
    }

    pub fn session(&mut self, number: i64, date: &str, time: &str, mode: &str) -> i64 {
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
    pub fn lap(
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
    pub fn stint(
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
    pub fn results(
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

    #[cfg(test)]
    pub fn drop_table(&mut self, name: &str) {
        self.tables.retain(|table| table.name != name);
    }

    #[cfg(test)]
    pub fn drop_column(&mut self, table: &str, column: &str) {
        let table = self.table(table);
        let at = table.columns.iter().position(|c| c == column).unwrap();
        table.columns.remove(at);
        for row in &mut table.rows {
            row.remove(at);
        }
    }

    /// Its files in the newer format, with the folder they are in.
    pub fn sqlite_files(&self) -> Vec<(String, Vec<u8>)> {
        let dir = tempfile::tempdir().unwrap();
        let statistics = |table: &&Table| {
            table.name.starts_with("St") && table.name != "StrafpunkteItems"
                || table.name.starts_with("Einzel")
        };
        let (second, first): (Vec<&Table>, Vec<&Table>) = self.tables.iter().partition(statistics);
        let mut files = Vec::new();
        for (name, tables) in [("cpv2stamm", first), ("cpv2statistik", second)] {
            let path = dir.path().join(name);
            sqlite_file(&path, &tables);
            files.push((format!("Data/{name}"), std::fs::read(path).unwrap()));
        }
        files
    }

    /// Its files in the older format.
    pub fn paradox_files(&self) -> Vec<(String, Vec<u8>)> {
        let mut files = Vec::new();
        for table in &self.tables {
            let (rows, texts) = paradox_files(table);
            files.push((format!("Old/{}.DB", table.name), rows));
            files.push((format!("Old/{}.MB", table.name), texts));
        }
        files
    }
}

pub const POINTS: &str = "<PunkteTabelle><Platz Punkte=\"10\">1</Platz><Platz Punkte=\"6\">2</Platz>\
    <Punkteberechnung>0</Punkteberechnung><ZpPoleQuali>1</ZpPoleQuali></PunkteTabelle>";

pub const TEMPLATE: &str = "<items><RennbahnName>Höhenring</RennbahnName><AktiveSlots Slot1=\"1\" Slot2=\"2\"/>\
    <PunkteTabelle><Platz Punkte=\"3\">1</Platz></PunkteTabelle>\
    <Rennen rbRennenZeit=\"false\" ZeitAuswertungedRennRunden=\"25\" rbRennenTeilStrecke=\"true\" \
    TeilStreckeAuswertungedRennZeit=\"10\" TeilStreckeAuswertungrbZeitMin=\"true\"/>\
    <Fahrer F1=\"Zoë Größmann\" F2=\"\" F10=\"Jürgen Öhm\">3</Fahrer>\
    <QualiModus>2</QualiModus><QualiRunden>4</QualiRunden>\
    <QualiAufEinerSpur>true</QualiAufEinerSpur><QualiSpur>2</QualiSpur></items>";

/// Two heats with their races, one nobody has a race for and one planned.
pub fn series() -> String {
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
