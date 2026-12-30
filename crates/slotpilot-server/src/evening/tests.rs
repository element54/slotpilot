use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use slotpilot_cc::TrackEvent;
use slotpilot_store::uuids::new_uuid;
use slotpilot_store::{
    Database, DriverInput, EveningTemplateInput, ForeignTrack, PointsScheme, Role, Series,
    SeriesInput, TeamInput, TemplateSection,
};

use super::*;
use crate::app::tests::{app, app_on, snapshot};

const STAFF: Option<Role> = Some(Role::RaceControl);

fn send(app: &App, message: Value) {
    let text = message.to_string();
    app.handle(&text, STAFF)
        .unwrap_or_else(|error| panic!("{text}: {error:?}"));
}

fn section(kind: SectionKind, profile: &str) -> TemplateSection {
    TemplateSection {
        kind,
        race_profile: profile.to_owned(),
    }
}

/// A template of practice, qualifying and two races.
fn template(app: &App) -> EveningTemplateId {
    let template = app
        .roster()
        .db()
        .create_evening_template(&EveningTemplateInput {
            name: "Club night".to_owned(),
            sections: vec![
                section(SectionKind::Practice, "laps-10"),
                section(SectionKind::Qualifying, "time-5min"),
                section(SectionKind::Race, "laps-10"),
                section(SectionKind::Race, "laps-50"),
            ],
        })
        .unwrap();
    EveningTemplateId(template.id)
}

fn driver(app: &App, name: &str) -> i64 {
    let input = DriverInput::named(name, &name[..3]);
    app.roster().db().create_driver(&input).unwrap().id.0
}

fn alone(driver: i64) -> EntrantInput {
    EntrantInput {
        driver,
        car: None,
        team: None,
        co_drivers: Vec::new(),
    }
}

/// Anna on lane 0.
fn anna(app: &App) {
    let id = driver(app, "Anna");
    send(
        app,
        json!({"type": "assign_lane", "lane": 0, "driver": id, "car": null}),
    );
}

/// A series of Anna and Bert with a qualifying and a race on each of its
/// two evenings, and a second track.
struct Cup {
    series: SeriesId,
    days: Vec<i64>,
    anna: i64,
    bert: i64,
}

fn cup(app: &App, folder: &tempfile::TempDir) -> Cup {
    let tracks = folder.path().join("tracks");
    let track = std::fs::read_to_string(tracks.join("standard.json")).unwrap();
    std::fs::write(tracks.join("away.json"), track).unwrap();
    send(app, json!({"type": "reload_profiles"}));
    let (anna, bert) = (driver(app, "Anna"), driver(app, "Bert"));
    let db = app.roster().db();
    let series = db
        .create_series(&SeriesInput {
            name: "Cup".to_owned(),
            scheme: PointsScheme::f1(),
            ..SeriesInput::default()
        })
        .unwrap();
    let series = SeriesId(series.id);
    db.set_series_entrants(series, &[alone(anna), alone(bert)])
        .unwrap();
    db.set_series_plan(
        series,
        &[
            section(SectionKind::Qualifying, "time-5min"),
            section(SectionKind::Race, "laps-10"),
        ],
    )
    .unwrap();
    let on = |date: &str| EveningInput {
        date: Some(date.to_owned()),
        track: Some("away".to_owned()),
        ..EveningInput::default()
    };
    let days = db
        .plan_evenings(Some(series), &[on("2027-01-08"), on("2027-02-05")])
        .unwrap();
    Cup {
        series,
        days: days.into_iter().map(|id| id.0).collect(),
        anna,
        bert,
    }
}

impl Cup {
    fn held(&self, app: &App) -> Series {
        app.roster().db().series(self.series).unwrap().unwrap()
    }

    /// Whether each round has its race and its qualifying.
    fn counted(&self, app: &App) -> Vec<(bool, bool)> {
        let rounds = self.held(app).rounds.into_iter();
        rounds
            .map(|round| (round.race.is_some(), round.qualifying.is_some()))
            .collect()
    }
}

/// Lets a car pass start/finish on lane 0.
fn pass(app: &App, events: &Receiver<TrackEvent>) {
    send(app, json!({"type": "sim_pass", "lane": 0}));
    app.main_event(events.try_recv().unwrap());
}

/// Starts what is set up, drives two passes and ends it.
fn drive(app: &App, events: &Receiver<TrackEvent>) {
    send(app, json!({"type": "start"}));
    pass(app, events);
    pass(app, events);
    if snapshot(app)["state"] != "over" {
        send(app, json!({"type": "pause"}));
        send(app, json!({"type": "end"}));
    }
}

/// [`drive`] and on to the next section.
fn drive_on(app: &App, events: &Receiver<TrackEvent>) {
    drive(app, events);
    send(app, json!({"type": "back_to_setup"}));
}

fn statuses(app: &App) -> Vec<Value> {
    snapshot(app)["evening"]["sections"]
        .as_array()
        .unwrap()
        .iter()
        .map(|section| section["status"].clone())
        .collect()
}

/// Who is in the field, by id.
fn field(app: &App) -> Vec<i64> {
    let ids = app.session().entrant_ids();
    ids.into_iter().map(|entrant| entrant.driver).collect()
}

fn stored(app: &App, id: i64) -> Evening {
    let evening = app.roster().db().evening(EveningId(id)).unwrap();
    evening.unwrap()
}

/// An app with its database, to start the service anew on.
fn lasting() -> (
    App,
    Receiver<TrackEvent>,
    tempfile::TempDir,
    Arc<Mutex<Database>>,
) {
    let folder = tempfile::tempdir().unwrap();
    let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
    let (app, events) = app_on(&folder, db.clone());
    (app, events, folder, db)
}

#[test]
fn an_evening_sets_up_its_sections_one_after_the_other() {
    let (app, events, _folder) = app();
    anna(&app);
    let template = template(&app);
    let evening = app.start_evening(template, None).unwrap();
    assert_eq!(evening.name, "Club night");
    assert_eq!(evening.sections[1].profile_name, "5 minutes");
    // Who and where were chosen in setup.
    assert_eq!(evening.day.entrants.len(), 1);
    assert_eq!(evening.day.track.as_deref(), Some("standard"));
    // Only one at a time.
    assert!(matches!(
        app.start_evening(template, None),
        Err(BeginError::Plan(PlanError::Evening(
            EveningError::AlreadyOpen
        )))
    ));
    let shown = snapshot(&app);
    assert_eq!(shown["kind"], "practice");
    assert_eq!(shown["race_profile"]["id"], "laps-10");
    assert_eq!(shown["evening"]["current"], 0);
    assert_eq!(shown["evening"]["running"], Value::Null);
    assert_eq!(shown["evening"]["status"], "under_way");
    assert_eq!(shown["evening"].get("series"), None);

    drive(&app, &events);
    assert_eq!(snapshot(&app)["evening"]["running"], Value::Null);
    assert_eq!(statuses(&app)[0], "done");
    assert_eq!(snapshot(&app)["evening"]["current"], 1);
    // Set up only back in setup.
    send(&app, json!({"type": "back_to_setup"}));
    let shown = snapshot(&app);
    assert_eq!(shown["kind"], "qualifying");
    assert_eq!(shown["race_profile"]["id"], "time-5min");
    assert_eq!(shown["evening"]["running"], Value::Null);

    // Skipped: the race comes next, with the start order of the
    // qualifying only after one.
    app.change_evening(evening.id, EveningAction::Skip(1))
        .unwrap();
    let shown = snapshot(&app);
    assert_eq!(shown["kind"], "race");
    assert_eq!(app.session().setup_choices().order, StartOrder::Random);
    // Race control may choose otherwise for once: it stays chosen.
    send(&app, json!({"type": "select_kind", "kind": "mini"}));
    assert_eq!(snapshot(&app)["kind"], "mini");
    assert_eq!(statuses(&app), ["done", "skipped", "pending", "pending"]);
    send(&app, json!({"type": "select_kind", "kind": "race"}));
    drive_on(&app, &events);
    assert_eq!(snapshot(&app)["race_profile"]["id"], "laps-50");

    // The qualifying after all.
    app.change_evening(evening.id, EveningAction::Repeat(1))
        .unwrap();
    assert_eq!(snapshot(&app)["kind"], "qualifying");
    drive_on(&app, &events);
    assert_eq!(statuses(&app), ["done", "done", "done", "pending"]);
    assert_eq!(app.session().setup_choices().order, StartOrder::Qualifying);
    drive(&app, &events);
    // Its result may still be changed or thrown away.
    assert_eq!(snapshot(&app)["evening"]["status"], "under_way");
    assert_eq!(snapshot(&app)["evening"]["current"], Value::Null);
    send(&app, json!({"type": "back_to_setup"}));

    // Nothing left: it closed by itself and is still shown.
    assert_eq!(snapshot(&app)["evening"]["status"], "done");
    assert!(app.open_evening().is_none());
    let finished = stored(&app, evening.id);
    assert!(finished.finished_at.is_some());
    let overview = app.roster().db().evening_overview(&finished).unwrap();
    assert_eq!(overview.final_race, Some(3));
    assert_eq!(overview.rows.len(), 1);
    assert_eq!(overview.rows[0].place, Some(1));
    assert!(overview.rows[0].pole);
    assert!(matches!(
        app.change_evening(evening.id, EveningAction::Skip(3)),
        Err(EveningError::Finished)
    ));
    // Until something else runs.
    send(&app, json!({"type": "select_kind", "kind": "practice"}));
    send(&app, json!({"type": "start"}));
    assert_eq!(snapshot(&app).get("evening"), None);
}

#[test]
fn a_run_beside_the_plan_leads_back_to_the_section_next() {
    let (app, events, folder) = app();
    let cup = cup(&app, &folder);
    app.begin_evening(cup.days[0], Attendance::default())
        .unwrap();
    assert_eq!(snapshot(&app)["evening"]["track"], "away");
    // A practice first, on another track.
    send(&app, json!({"type": "select_kind", "kind": "practice"}));
    send(&app, json!({"type": "select_race", "id": "laps-10"}));
    send(&app, json!({"type": "select_track", "id": "standard"}));
    assert_eq!(snapshot(&app)["evening"]["track"], "away");
    drive(&app, &events);
    assert_eq!(statuses(&app), ["pending", "pending"]);
    send(&app, json!({"type": "back_to_setup"}));
    let shown = snapshot(&app);
    assert_eq!(shown["kind"], "qualifying");
    assert_eq!(shown["race_profile"]["id"], "time-5min");

    // The same once every section is driven and the evening is open again:
    // leaving the run closes it, throwing it away does not.
    drive_on(&app, &events);
    drive_on(&app, &events);
    assert_eq!(snapshot(&app)["evening"]["status"], "done");
    app.reopen_evening(cup.days[0], None).unwrap();
    send(&app, json!({"type": "select_kind", "kind": "practice"}));
    drive(&app, &events);
    send(&app, json!({"type": "discard"}));
    assert_eq!(snapshot(&app)["evening"]["status"], "under_way");
    drive_on(&app, &events);
    assert_eq!(snapshot(&app)["evening"]["status"], "done");
    assert_eq!(cup.counted(&app)[0], (true, true));
}

#[test]
fn a_race_thrown_away_while_its_result_is_shown_leaves_the_evening_open() {
    let (app, events, folder) = app();
    let cup = cup(&app, &folder);
    app.begin_evening(cup.days[0], Attendance::default())
        .unwrap();
    drive_on(&app, &events);
    drive(&app, &events);
    assert_eq!(statuses(&app), ["done", "done"]);
    assert_eq!(cup.counted(&app)[0], (true, true));
    send(&app, json!({"type": "discard"}));
    assert_eq!(statuses(&app), ["done", "pending"]);
    assert_eq!(snapshot(&app)["evening"]["status"], "under_way");
    assert_eq!(cup.counted(&app)[0], (false, true));
    drive_on(&app, &events);
    assert_eq!(snapshot(&app)["evening"]["status"], "done");
    assert_eq!(cup.counted(&app)[0], (true, true));
}

#[test]
fn beginning_sets_up_the_track_the_drivers_and_the_first_section() {
    let (app, events, folder) = app();
    let cup = cup(&app, &folder);
    let cleo = driver(&app, "Cleo");
    // Something else was chosen before, with a length of its own.
    send(
        &app,
        json!({"type": "set_entrants", "entrants": [{"driver": cleo, "car": null}]}),
    );
    send(
        &app,
        json!({"type": "set_length", "kind": "race", "length": {"kind": "laps", "laps": 15}}),
    );
    // Bert is away, a guest is there.
    let there = Attendance {
        entrants: Some(vec![alone(cup.anna), alone(cleo)]),
        ..Attendance::default()
    };
    let evening = app.begin_evening(cup.days[0], there).unwrap();
    assert_eq!(evening.status(), EveningStatus::UnderWay);
    let shown = snapshot(&app);
    assert_eq!(shown["state"], "setup");
    assert_eq!(shown["kind"], "qualifying");
    assert_eq!(shown["track"]["id"], "away");
    assert_eq!(shown["race_profile"]["id"], "time-5min");
    assert_eq!(
        app.session().setup_choices().lengths,
        slotpilot_store::Lengths::default()
    );
    assert_eq!(field(&app), [cup.anna, cleo]);
    let lanes = shown["track"]["lanes"].as_array().unwrap();
    assert_eq!(lanes[0]["driver"]["id"], cup.anna);
    assert_eq!(lanes[1]["driver"]["id"], cleo);
    let round = cup.held(&app).rounds[0].id;
    assert_eq!(
        shown["evening"]["series"],
        json!({"series": cup.series.0, "name": "Cup", "kind": "drivers", "round": round,
               "round_number": 1})
    );
    assert_eq!(shown["evening"]["date"], "2027-01-08");
    assert_eq!(shown["evening"].get("problems"), None);
    assert_eq!(
        shown["series_choice"],
        json!({"series": cup.series.0, "round": round})
    );

    // Bert comes late, on the race page: he stays for the next section.
    send(
        &app,
        json!({"type": "add_entrants", "entrants": [{"driver": cup.bert, "car": null}]}),
    );
    send(
        &app,
        json!({"type": "place_entrant", "driver": cleo, "lane": null}),
    );
    send(&app, json!({"type": "remove_entrant", "driver": cleo}));
    send(
        &app,
        json!({"type": "place_entrant", "driver": cup.bert, "lane": 1}),
    );
    drive_on(&app, &events);
    assert_eq!(snapshot(&app)["kind"], "race");
    assert_eq!(snapshot(&app)["track"]["id"], "away");
    assert_eq!(field(&app), [cup.anna, cup.bert]);
    let day = stored(&app, cup.days[0]).day;
    assert_eq!(day.entrants, [alone(cup.anna), alone(cup.bert)]);

    // All of it was that evening's alone.
    assert_eq!(cup.held(&app).entrants, [alone(cup.anna), alone(cup.bert)]);
    drive_on(&app, &events);
    send(&app, json!({"type": "remove_entrant", "driver": cup.anna}));
    let day = stored(&app, cup.days[0]).day;
    assert_eq!(
        day.entrants,
        [alone(cup.anna), alone(cup.bert)],
        "closed, it does not follow the setup any more"
    );
    let next = app
        .begin_evening(cup.days[1], Attendance::default())
        .unwrap();
    assert_eq!(next.day.entrants, [alone(cup.anna), alone(cup.bert)]);
    assert_eq!(field(&app), [cup.anna, cup.bert]);
}

/// More drivers than lanes qualify in groups: one section, one run, one
/// result.
#[test]
fn a_qualifying_in_groups_is_one_section() {
    let (app, events, folder) = app();
    let cup = cup(&app, &folder);
    let guests = ["Cleo", "Dora", "Emil"].map(|name| driver(&app, name));
    let everyone = [&[cup.anna, cup.bert], &guests[..]].concat();
    let there = Attendance {
        entrants: Some(everyone.iter().map(|&driver| alone(driver)).collect()),
        ..Attendance::default()
    };
    app.begin_evening(cup.days[0], there).unwrap();
    let lanes = snapshot(&app)["track"]["lanes"].as_array().unwrap().len();
    assert!(everyone.len() > lanes);
    send(&app, json!({"type": "start"}));
    pass(&app, &events);
    send(&app, json!({"type": "pause"}));
    send(&app, json!({"type": "end_run"}));
    assert_eq!(snapshot(&app)["state"], "between_runs");
    assert_eq!(snapshot(&app)["evening"]["running"], 0);
    assert_eq!(statuses(&app), ["pending", "pending"]);
    send(&app, json!({"type": "start"}));
    pass(&app, &events);
    send(&app, json!({"type": "pause"}));
    send(&app, json!({"type": "end"}));
    assert_eq!(statuses(&app), ["done", "pending"]);
    send(&app, json!({"type": "back_to_setup"}));
    assert_eq!(snapshot(&app)["kind"], "race");
    assert_eq!(field(&app), everyone);
}

#[test]
fn an_evening_begins_with_everything_or_not_at_all() {
    let (app, events, folder) = app();
    let cup = cup(&app, &folder);
    let cleo = driver(&app, "Cleo");
    let team = {
        let db = app.roster().db();
        let team = db.create_team(&TeamInput {
            name: "Red".to_owned(),
            short_name: "RED".to_owned(),
            spoken_name: None,
            members: vec![
                slotpilot_store::DriverId(cup.anna),
                slotpilot_store::DriverId(cup.bert),
            ],
        });
        team.unwrap().id.0
    };
    send(
        &app,
        json!({"type": "assign_lane", "lane": 1, "driver": cleo, "car": null}),
    );
    let before = app.session().setup_choices();
    let refused = |there: Attendance| {
        let error = app.begin_evening(cup.days[0], there).unwrap_err();
        assert_eq!(app.session().setup_choices(), before, "{error:?}");
        assert_eq!(
            stored(&app, cup.days[0]).status(),
            EveningStatus::Planned,
            "{error:?}"
        );
        assert_eq!(snapshot(&app).get("evening"), None, "{error:?}");
        error
    };
    let of = |entrants: Vec<EntrantInput>| Attendance {
        entrants: Some(entrants),
        ..Attendance::default()
    };
    assert!(matches!(
        refused(Attendance {
            track: Some("gone".to_owned()),
            ..Attendance::default()
        }),
        BeginError::UnknownTrack
    ));
    // Of any section, not only the first.
    let plan = vec![
        section(SectionKind::Practice, "laps-10"),
        section(SectionKind::Race, "gone"),
    ];
    assert!(matches!(
        refused(Attendance {
            plan: Some(plan),
            ..Attendance::default()
        }),
        BeginError::UnknownRaceProfile
    ));
    assert!(matches!(
        refused(Attendance {
            plan: Some(Vec::new()),
            ..Attendance::default()
        }),
        BeginError::Plan(PlanError::Evening(EveningError::InvalidSections))
    ));
    assert!(matches!(
        refused(of(vec![alone(999)])),
        BeginError::Entrants(EntrantError::UnknownDriver)
    ));
    assert!(matches!(
        refused(of(vec![alone(cup.anna), alone(cup.anna)])),
        BeginError::DriverTwice
    ));
    let red = EntrantInput {
        team: Some(team),
        co_drivers: vec![cup.bert],
        ..alone(cup.anna)
    };
    assert!(matches!(
        refused(of(vec![red])),
        BeginError::Plan(PlanError::Series(SeriesError::WrongEntrants))
    ));
    app.roster()
        .db()
        .set_series_closed(cup.series, true)
        .unwrap();
    assert!(matches!(
        refused(Attendance::default()),
        BeginError::Plan(PlanError::Series(SeriesError::Closed))
    ));
    app.roster()
        .db()
        .set_series_closed(cup.series, false)
        .unwrap();

    // Not while something runs, nor a second one.
    send(&app, json!({"type": "select_kind", "kind": "practice"}));
    send(&app, json!({"type": "start"}));
    assert!(matches!(
        app.begin_evening(cup.days[0], Attendance::default()),
        Err(BeginError::NotInSetup)
    ));
    send(&app, json!({"type": "discard"}));
    app.begin_evening(cup.days[0], Attendance::default())
        .unwrap();
    drive_on(&app, &events);
    let before = app.session().setup_choices();
    assert!(matches!(
        app.begin_evening(cup.days[1], Attendance::default()),
        Err(BeginError::Plan(PlanError::Evening(
            EveningError::AlreadyOpen
        )))
    ));
    assert_eq!(app.session().setup_choices(), before);
    assert!(matches!(
        app.begin_evening(cup.days[0], Attendance::default()),
        Err(BeginError::Plan(PlanError::NotPlanned))
    ));
}

#[test]
fn the_final_race_and_its_qualifying_go_to_the_evening_s_round() {
    let (app, events, folder) = app();
    let cup = cup(&app, &folder);
    // The second evening first: its round, not the first one open.
    app.begin_evening(cup.days[1], Attendance::default())
        .unwrap();
    drive(&app, &events);
    // Nothing assigned before the final race.
    assert_eq!(cup.counted(&app), [(false, false), (false, false)]);
    send(&app, json!({"type": "back_to_setup"}));
    drive(&app, &events);
    let shown = snapshot(&app);
    assert_eq!(shown["podium"]["series"]["name"], "Cup");
    assert_eq!(shown["podium"]["series"]["round_number"], 2);
    assert_eq!(cup.counted(&app), [(false, false), (true, true)]);
    send(&app, json!({"type": "back_to_setup"}));

    // A single race goes to no series by itself.
    send(&app, json!({"type": "select_kind", "kind": "race"}));
    drive_on(&app, &events);
    assert_eq!(cup.counted(&app), [(false, false), (true, true)]);
}

#[test]
fn an_evening_driven_at_another_installation_stays_closed() {
    let (app, events, folder) = app();
    let cup = cup(&app, &folder);
    let id = cup.days[0];
    app.begin_evening(id, Attendance::default()).unwrap();
    drive_on(&app, &events);
    drive_on(&app, &events);
    let there = ForeignTrack {
        uuid: new_uuid(),
        name: "Club next door".to_owned(),
        lanes: Vec::new(),
        as_of: None,
    };
    {
        let db = app.roster().db();
        db.keep_foreign_track(&there).unwrap();
        let on = EveningInput {
            foreign_track: Some(Some(there.uuid.to_string())),
            ..EveningInput::default()
        };
        db.update_day(EveningId(id), &on).unwrap();
    }
    // A run here would go into a day of the track there.
    for section in [None, Some(1)] {
        assert!(matches!(
            app.reopen_evening(id, section),
            Err(BeginError::Plan(PlanError::DrivenElsewhere))
        ));
    }
    assert_eq!(stored(&app, id).status(), EveningStatus::Done);
    assert_eq!(snapshot(&app)["track"]["id"], "away", "setup is as it was");
}

#[test]
fn a_section_repeated_after_the_evening_closed_counts_in_place_of_the_first() {
    let (app, events, folder) = app();
    let cup = cup(&app, &folder);
    let id = cup.days[0];
    let there = Attendance {
        entrants: Some(vec![alone(cup.anna)]),
        ..Attendance::default()
    };
    app.begin_evening(id, there).unwrap();
    drive_on(&app, &events);
    drive_on(&app, &events);
    let first = cup.held(&app).rounds[0].race.unwrap();
    // Meanwhile another race with other drivers on another track.
    send(&app, json!({"type": "select_track", "id": "standard"}));
    send(
        &app,
        json!({"type": "set_entrants", "entrants": [{"driver": cup.bert, "car": null}]}),
    );
    send(&app, json!({"type": "start"}));
    assert!(matches!(
        app.reopen_evening(id, None),
        Err(BeginError::NotInSetup)
    ));
    send(&app, json!({"type": "discard"}));

    // Opened again it waits for what to repeat, with its own drivers.
    let evening = app.reopen_evening(id, None).unwrap();
    assert_eq!((evening.current, evening.finished_at), (None, None));
    app.publish();
    assert_eq!(snapshot(&app)["evening"]["status"], "under_way");
    assert_eq!(field(&app), [cup.anna]);
    assert_eq!(snapshot(&app)["track"]["id"], "away");
    app.change_evening(id, EveningAction::Repeat(1)).unwrap();
    assert_eq!(snapshot(&app)["kind"], "race");
    drive_on(&app, &events);
    let second = cup.held(&app).rounds[0].race.unwrap();
    assert_ne!(first, second);
    assert_eq!(cup.counted(&app), [(true, true), (false, false)]);
    assert_eq!(snapshot(&app)["evening"]["status"], "done");

    // Or at once with the section.
    assert!(matches!(
        app.reopen_evening(id, Some(9)),
        Err(BeginError::Plan(PlanError::Evening(
            EveningError::UnknownSection
        )))
    ));
    assert_eq!(stored(&app, id).status(), EveningStatus::Done);
    app.reopen_evening(id, Some(1)).unwrap();
    assert_eq!(snapshot(&app)["evening"]["current"], 1);
    assert!(matches!(
        app.reopen_evening(id, None),
        Err(BeginError::Plan(PlanError::Evening(
            EveningError::AlreadyOpen
        )))
    ));
    // Thought better of it: the race driven stays.
    app.change_evening(id, EveningAction::Skip(1)).unwrap();
    assert_eq!(snapshot(&app)["evening"]["status"], "done");
    assert_eq!(cup.held(&app).rounds[0].race, Some(second));
}

#[test]
fn an_evening_finished_early_counts_its_last_race_and_goes_on_when_opened() {
    let (app, events, _folder) = app();
    anna(&app);
    let evening = app.start_evening(template(&app), None).unwrap();
    for _ in 0..3 {
        drive_on(&app, &events);
    }
    let closed = app
        .change_evening(evening.id, EveningAction::Finish)
        .unwrap();
    assert!(closed.finished_at.is_some());
    assert_eq!(closed.final_race(), Some(2));
    assert_eq!(snapshot(&app)["evening"]["status"], "done");
    app.reopen_evening(evening.id, None).unwrap();
    let shown = snapshot(&app);
    assert_eq!(shown["evening"]["current"], 3);
    assert_eq!(shown["race_profile"]["id"], "laps-50");
}

#[test]
fn a_closed_evening_is_set_aside_once_something_else_is_set_up() {
    let (app, events, _folder) = app();
    anna(&app);
    let evening = app.start_evening(template(&app), None).unwrap();
    assert_eq!(snapshot(&app)["evening"].get("set_aside"), None);
    for _ in 0..4 {
        drive_on(&app, &events);
    }
    let shown = snapshot(&app);
    assert_eq!(shown["evening"]["status"], "done");
    assert_eq!(shown["evening"].get("set_aside"), None);
    // The same again is nothing else.
    send(&app, json!({"type": "select_kind", "kind": "race"}));
    assert_eq!(snapshot(&app)["evening"].get("set_aside"), None);
    send(&app, json!({"type": "select_kind", "kind": "practice"}));
    assert_eq!(snapshot(&app)["evening"]["set_aside"], true);
    send(&app, json!({"type": "select_kind", "kind": "race"}));
    assert_eq!(snapshot(&app)["evening"]["set_aside"], true);
    // Opened again it is the one under way.
    app.reopen_evening(evening.id, None).unwrap();
    assert_eq!(snapshot(&app)["evening"].get("set_aside"), None);
}

#[test]
fn an_evening_finished_while_a_result_shows_is_still_shown_after_it() {
    let (app, events, _folder) = app();
    anna(&app);
    let evening = app.start_evening(template(&app), None).unwrap();
    for _ in 0..2 {
        drive_on(&app, &events);
    }
    drive(&app, &events);
    app.change_evening(evening.id, EveningAction::Finish)
        .unwrap();
    assert_eq!(snapshot(&app)["state"], "over");
    assert_eq!(snapshot(&app)["evening"]["status"], "done");
    send(&app, json!({"type": "back_to_setup"}));
    let shown = snapshot(&app);
    assert_eq!(shown["evening"]["status"], "done");
    assert_eq!(shown["evening"].get("set_aside"), None);
    send(&app, json!({"type": "start"}));
    assert_eq!(snapshot(&app).get("evening"), None);
}

#[test]
fn race_control_sees_why_an_evening_does_not_count() {
    let (app, events, folder) = app();
    let cup = cup(&app, &folder);
    app.begin_evening(cup.days[0], Attendance::default())
        .unwrap();
    drive_on(&app, &events);
    let problems = |app: &App| snapshot(app)["evening"].get("problems").cloned();
    assert_eq!(problems(&app), None);
    // Two drivers share a lane: a team, in a series of drivers.
    let share = json!({"type": "assign_lane", "lane": 0, "driver": cup.anna, "car": null,
                       "co_drivers": [cup.bert]});
    send(&app, share);
    assert_eq!(problems(&app), Some(json!(["wrong_entrants"])));
    drive(&app, &events);
    assert_eq!(problems(&app), Some(json!(["wrong_entrants"])));
    assert_eq!(cup.counted(&app)[0], (false, false));
    send(&app, json!({"type": "discard"}));
    let split = json!({"type": "set_entrants", "entrants": [
        {"driver": cup.anna, "car": null}, {"driver": cup.bert, "car": null}]});
    send(&app, split);
    assert_eq!(problems(&app), None);

    // The series is closed meanwhile: as soon as it is open again, the
    // race counts, also once the evening closed.
    let close = |closed: bool| {
        let db = app.roster().db();
        db.set_series_closed(cup.series, closed).unwrap();
        drop(db);
        app.evening_changed();
    };
    close(true);
    assert_eq!(problems(&app), Some(json!(["series_closed"])));
    drive_on(&app, &events);
    assert_eq!(snapshot(&app)["evening"]["status"], "done");
    assert_eq!(problems(&app), Some(json!(["series_closed"])));
    assert_eq!(cup.counted(&app)[0], (false, false));
    close(false);
    assert_eq!(problems(&app), None);
    assert_eq!(cup.counted(&app)[0], (true, true));
    // Closed after it counted is no problem.
    close(true);
    assert_eq!(problems(&app), None);
}

#[test]
fn a_race_profile_deleted_meanwhile_is_told_and_taken_once_it_is_back() {
    let (app, events, folder) = app();
    let cup = cup(&app, &folder);
    app.begin_evening(cup.days[0], Attendance::default())
        .unwrap();
    drive(&app, &events);
    let file = folder.path().join("races/laps-10.json");
    let kept = std::fs::read_to_string(&file).unwrap();
    std::fs::remove_file(&file).unwrap();
    send(&app, json!({"type": "back_to_setup"}));
    send(&app, json!({"type": "reload_profiles"}));
    app.evening.lock_or_recover().applied = None;
    app.publish();
    let shown = snapshot(&app);
    assert_eq!(
        shown["evening"]["problems"],
        json!(["unknown_race_profile"])
    );
    assert_eq!(shown["race_profile"]["id"], "time-5min");
    std::fs::write(&file, kept).unwrap();
    send(&app, json!({"type": "reload_profiles"}));
    let shown = snapshot(&app);
    assert_eq!(shown["evening"].get("problems"), None);
    assert_eq!(shown["race_profile"]["id"], "laps-10");
}

#[test]
fn an_evening_goes_on_when_its_series_is_deleted() {
    let (app, events, folder) = app();
    let cup = cup(&app, &folder);
    app.begin_evening(cup.days[0], Attendance::default())
        .unwrap();
    drive_on(&app, &events);
    app.roster().db().delete_series(cup.series).unwrap();
    app.evening_changed();
    let shown = snapshot(&app);
    assert_eq!(shown["evening"]["name"], "Cup 1");
    assert_eq!(shown["evening"].get("series"), None);
    assert_eq!(shown.get("series_choice"), None);
    drive_on(&app, &events);
    let shown = snapshot(&app);
    assert_eq!(shown["evening"]["status"], "done");
    assert_eq!(shown["evening"].get("problems"), None);
    assert_eq!(stored(&app, cup.days[0]).runs().len(), 2);
}

/// One of its own, under way or closed, becomes a round of a series, and
/// one of a series leaves it: with what it drove.
#[test]
fn an_evening_changes_its_series_under_way_and_closed() {
    let (app, events, folder) = app();
    let cup = cup(&app, &folder);
    anna(&app);
    let evening = app.start_evening(template(&app), None).unwrap();
    let id = EveningId(evening.id);
    drive_on(&app, &events);
    app.change_days(|db| db.put_in_series(id, cup.series, None))
        .unwrap();
    // Dated the day it began, before those planned.
    assert_eq!(snapshot(&app)["evening"]["series"]["round_number"], 1);
    for _ in 1..4 {
        drive_on(&app, &events);
    }
    assert_eq!(snapshot(&app)["evening"]["status"], "done");
    assert_eq!(cup.counted(&app)[0], (true, true));

    app.change_days(|db| db.take_out_of_series(id)).unwrap();
    assert_eq!(snapshot(&app)["evening"].get("series"), None);
    assert_eq!(cup.counted(&app).len(), 2);
    app.change_days(|db| db.put_in_series(id, cup.series, None))
        .unwrap();
    assert_eq!(cup.counted(&app)[0], (true, true));
    app.change_days(|db| db.delete_day(id)).unwrap();
    assert_eq!(snapshot(&app).get("evening"), None);
    assert_eq!(cup.counted(&app).len(), 2);
}

#[test]
fn an_evening_goes_on_over_midnight() {
    let (app, events, folder, db) = lasting();
    let cup = cup(&app, &folder);
    let sections = vec![
        EveningSection {
            kind: SectionKind::Race,
            race_profile: "laps-10".to_owned(),
            profile_name: "10 laps".to_owned(),
            status: SectionStatus::Pending,
            run: None,
        };
        2
    ];
    // Begun long before the races of now; the day planned stays its day.
    let mut evening = stored(&app, cup.days[0]);
    let start = EveningStart {
        at: "2026-01-08T22:55:00Z".to_owned(),
        sections,
        ..EveningStart::default()
    };
    db.lock()
        .unwrap()
        .begin_evening(&mut evening, start)
        .unwrap();
    app.load_evening();
    send(
        &app,
        json!({"type": "set_entrants", "entrants": [{"driver": cup.anna, "car": null}]}),
    );
    drive_on(&app, &events);
    drive_on(&app, &events);
    assert_eq!(cup.counted(&app), [(true, false), (false, false)]);
    let day = stored(&app, cup.days[0]);
    assert_eq!(day.status(), EveningStatus::Done);
    assert_eq!(day.day.date.as_deref(), Some("2027-01-08"));
}

#[test]
fn an_evening_goes_on_after_a_restart_of_the_service() {
    let (app, events, folder, db) = lasting();
    anna(&app);
    app.start_evening(template(&app), None).unwrap();
    send(&app, json!({"type": "start"}));
    pass(&app, &events);
    app.tick();
    drop(app);

    let (app, events) = app_on(&folder, db.clone());
    assert_eq!(snapshot(&app)["evening"]["current"], 0);
    send(&app, json!({"type": "recover_run"}));
    assert_eq!(snapshot(&app)["evening"]["running"], 0);
    send(&app, json!({"type": "resume"}));
    pass(&app, &events);
    send(&app, json!({"type": "end"}));
    assert_eq!(statuses(&app)[0], "done");
    send(&app, json!({"type": "back_to_setup"}));
    assert_eq!(snapshot(&app)["kind"], "qualifying");
    drop(app);

    // Kept until finished, also without a run.
    let (app, _events) = app_on(&folder, db);
    assert_eq!(snapshot(&app)["kind"], "qualifying");
    assert_eq!(statuses(&app)[0], "done");
}

/// The service stops hard in every phase of an evening of a series.
#[test]
fn nothing_of_an_evening_is_lost_whenever_the_service_stops() {
    let (app, _events, folder, db) = lasting();
    let cup = cup(&app, &folder);
    drop(app);
    let again = || app_on(&folder, db.clone());

    // Right after it began: its track, drivers and section are set up.
    let (app, _events) = again();
    app.begin_evening(cup.days[0], Attendance::default())
        .unwrap();
    drop(app);
    let (app, events) = again();
    let shown = snapshot(&app);
    assert_eq!(shown["track"]["id"], "away");
    assert_eq!(shown["kind"], "qualifying");
    assert_eq!(field(&app), [cup.anna, cup.bert]);

    // With the result of the qualifying on the screen.
    drive(&app, &events);
    drop(app);
    let (app, events) = again();
    app.publish();
    assert_eq!(statuses(&app), ["done", "pending"]);
    assert_eq!(snapshot(&app)["kind"], "race");
    assert_eq!(app.session().setup_choices().order, StartOrder::Qualifying);

    // The race is driven, but the crash came before it went to its round
    // and before the evening closed.
    drive(&app, &events);
    drop(app);
    {
        let db = db.lock().unwrap();
        let race = cup_race(&db, cup.series);
        db.unassign_result(cup.series, slotpilot_store::ResultId(race))
            .unwrap();
        let mut evening = db.open_evening().unwrap().unwrap();
        evening.series = None;
        db.save_evening(&evening).unwrap();
    }
    let (app, _events) = again();
    app.publish();
    assert_eq!(cup.counted(&app)[0], (true, true));
    assert_eq!(stored(&app, cup.days[0]).status(), EveningStatus::Done);
    drop(app);

    // Opened again to repeat the race.
    let (app, _events) = again();
    app.reopen_evening(cup.days[0], Some(1)).unwrap();
    drop(app);
    let (app, events) = again();
    let shown = snapshot(&app);
    assert_eq!(shown["evening"]["current"], 1);
    assert_eq!(shown["kind"], "race");
    let before = cup.held(&app).rounds[0].race;
    drive_on(&app, &events);
    assert_ne!(cup.held(&app).rounds[0].race, before);
    assert_eq!(cup.counted(&app)[0], (true, true));
}

fn cup_race(db: &Database, series: SeriesId) -> i64 {
    let series = db.series(series).unwrap().unwrap();
    series.rounds[0].race.unwrap()
}

#[test]
fn an_evening_under_way_goes_to_the_series_0_3_0_had_chosen() {
    let (app, _events, folder, db) = lasting();
    let cup = cup(&app, &folder);
    anna(&app);
    let evening = app.start_evening(template(&app), None).unwrap();
    // As 0.3.0 kept it: the series with the setup choices, and nobody and
    // no place with the evening.
    let choices = |series: Value| {
        let mut choices = serde_json::to_value(app.session().setup_choices()).unwrap();
        choices["series"] = series;
        db.lock()
            .unwrap()
            .set_setup_choices(&choices.to_string())
            .unwrap();
    };
    choices(json!({"series": cup.series.0, "round": null}));
    let (later, events) = app_on(&folder, db.clone());
    let round = cup.held(&later).rounds[0].id;
    let shown = snapshot(&later);
    assert_eq!(shown["evening"]["series"]["round"], round);
    assert_eq!(shown["evening"]["name"], "Cup 1");
    for _ in 0..4 {
        drive_on(&later, &events);
    }
    assert_eq!(cup.counted(&later), [(true, true), (false, false)]);
    drop(later);

    // Without an evening the choice is over: results go nowhere.
    choices(json!({"series": cup.series.0, "round": null}));
    let (later, _events) = app_on(&folder, db.clone());
    assert_eq!(snapshot(&later).get("series_choice"), None);
    assert_eq!(stored(&later, evening.id).status(), EveningStatus::Done);
    drop(later);
    // Nor does one of a series that is gone do any harm.
    choices(json!({"series": 999, "round": 1}));
    let (_later, _events) = app_on(&folder, db);
}

/// 0.3.0 left an evening open until race control finished it, and a series
/// chosen later, for a race alone, stayed chosen: the update must not take
/// the race driven before into its table.
#[test]
fn an_evening_driven_before_0_3_0_chose_a_series_stays_of_none() {
    let (app, events, folder, db) = lasting();
    let cup = cup(&app, &folder);
    anna(&app);
    let evening = app.start_evening(template(&app), None).unwrap();
    for _ in 0..3 {
        drive_on(&app, &events);
    }
    drive(&app, &events);
    let mut choices = serde_json::to_value(app.session().setup_choices()).unwrap();
    choices["series"] = json!({"series": cup.series.0, "round": null});
    drop(app);
    db.lock()
        .unwrap()
        .set_setup_choices(&choices.to_string())
        .unwrap();
    assert!(db.lock().unwrap().open_evening().unwrap().is_some());

    let (later, _events) = app_on(&folder, db);
    later.publish();
    assert_eq!(cup.counted(&later), [(false, false), (false, false)]);
    let driven = stored(&later, evening.id);
    assert_eq!(driven.day.round, None);
    assert_eq!(driven.name, "Club night");
}

/// A race after a qualifying of the evening starts by that one, whatever was
/// qualified elsewhere in between, and never by one of another evening.
#[test]
fn a_race_starts_by_the_qualifying_of_its_own_evening() {
    let (app, events, folder) = app();
    let cup = cup(&app, &folder);
    let ranking = |app: &App| app.session().setup_choices().qualifying_result;
    app.begin_evening(cup.days[0], Attendance::default())
        .unwrap();
    // Anna is on lane 0, where the laps are driven.
    drive_on(&app, &events);
    drive_on(&app, &events);
    assert_eq!(ranking(&app), Some(vec![cup.anna, cup.bert]));
    let there = Attendance {
        entrants: Some(vec![alone(cup.bert), alone(cup.anna)]),
        ..Attendance::default()
    };
    app.begin_evening(cup.days[1], there).unwrap();
    app.session().place_entrant(cup.bert, Some(0)).unwrap();
    drive_on(&app, &events);
    assert_eq!(ranking(&app), Some(vec![cup.bert, cup.anna]));
    drive_on(&app, &events);

    // Repeated on the first evening, the race starts as it did there.
    app.reopen_evening(cup.days[0], Some(1)).unwrap();
    let choices = app.session().setup_choices();
    assert_eq!(choices.order, StartOrder::Qualifying);
    assert_eq!(choices.qualifying_result, Some(vec![cup.anna, cup.bert]));
    drive_on(&app, &events);

    // An evening without a qualifying starts by none.
    let race = [section(SectionKind::Race, "laps-10")];
    let input = EveningInput {
        name: "Sprint".to_owned(),
        plan: Some(race.to_vec()),
        ..EveningInput::default()
    };
    let sprint = app
        .change_days(|db| db.plan_evenings(None, &[input]))
        .unwrap()[0];
    app.begin_evening(sprint.0, Attendance::default()).unwrap();
    assert_eq!(app.session().setup_choices().order, StartOrder::Random);
}

/// A finished qualifying thrown away is driven again before the race, which
/// has no order by one until then: as before the first.
#[test]
fn a_qualifying_thrown_away_is_driven_again_before_its_race() {
    let (app, events, folder, db) = lasting();
    let cup = cup(&app, &folder);
    let choices = |app: &App| app.session().setup_choices();
    app.begin_evening(cup.days[0], Attendance::default())
        .unwrap();
    let begun = choices(&app).order;
    drive_on(&app, &events);
    assert_eq!(choices(&app).order, StartOrder::Qualifying);

    // Repeated, then thrown away with its result on show.
    app.change_evening(cup.days[0], EveningAction::Repeat(0))
        .unwrap();
    drive(&app, &events);
    assert_eq!(statuses(&app), ["done", "pending"]);
    send(&app, json!({"type": "discard"}));
    assert_eq!(statuses(&app), ["pending", "pending"]);
    let shown = snapshot(&app);
    assert_eq!(shown["evening"]["current"], 0);
    assert_eq!(shown["kind"], "qualifying");
    assert_eq!(choices(&app).qualifying_result, None);
    assert!(choices(&app).qualifying_best.is_empty());
    // Also once the service starts again.
    drop(app);
    let (app, events) = app_on(&folder, db);
    assert_eq!(choices(&app).qualifying_result, None);
    assert_eq!(snapshot(&app)["kind"], "qualifying");

    // Without one the race starts as on a day without a qualifying.
    app.change_evening(cup.days[0], EveningAction::Skip(0))
        .unwrap();
    assert_eq!(snapshot(&app)["kind"], "race");
    assert_eq!(choices(&app).order, begun);
    assert_eq!(choices(&app).qualifying_result, None);
    // Driven after all, it sets the order again.
    app.change_evening(cup.days[0], EveningAction::Repeat(0))
        .unwrap();
    drive_on(&app, &events);
    assert_eq!(choices(&app).order, StartOrder::Qualifying);
    let ranking = choices(&app).qualifying_result;
    assert_eq!(ranking, Some(vec![cup.anna, cup.bert]));
    drive_on(&app, &events);
    assert_eq!(cup.counted(&app)[0], (true, true));
}
