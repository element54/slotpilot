//! Conversions of the race and its results to what the browsers and
//! the saved results get.

use super::*;

/// The correction for the race logic.
pub(super) fn correction_of(correction: CorrectionDto) -> Correction {
    match correction {
        CorrectionDto::SplitLap { lap } => Correction::SplitLap { lap },
        CorrectionDto::RemoveLap { lap } => Correction::RemoveLap { lap },
        CorrectionDto::SetLapTime { lap, time_ms } => Correction::SetLapTime {
            lap,
            time: Duration::from_millis(time_ms),
        },
        CorrectionDto::AdjustLaps { laps } => Correction::AdjustLaps(laps),
    }
}

pub(super) fn correction_dto(correction: Correction) -> CorrectionDto {
    match correction {
        Correction::SplitLap { lap } => CorrectionDto::SplitLap { lap },
        Correction::RemoveLap { lap } => CorrectionDto::RemoveLap { lap },
        Correction::SetLapTime { lap, time } => CorrectionDto::SetLapTime {
            lap,
            time_ms: saturating_millis(time),
        },
        Correction::AdjustLaps(laps) => CorrectionDto::AdjustLaps { laps },
    }
}

pub(super) fn result_correction_kind(correction: Correction) -> ResultCorrectionKind {
    match correction {
        Correction::SplitLap { lap } => ResultCorrectionKind::SplitLap { lap },
        Correction::RemoveLap { lap } => ResultCorrectionKind::RemoveLap { lap },
        Correction::SetLapTime { lap, time } => ResultCorrectionKind::SetLapTime {
            lap,
            time_ms: saturating_millis(time),
        },
        Correction::AdjustLaps(laps) => ResultCorrectionKind::AdjustLaps { laps },
    }
}

pub(super) fn knockout_every(every: KnockoutInterval) -> Mode {
    match every {
        KnockoutInterval::Laps(laps) => Mode::Laps { laps },
        KnockoutInterval::Time(duration) => Mode::Time {
            duration_ms: saturating_millis(duration),
        },
    }
}

pub(super) fn round_dto(round: Round) -> RoundDto {
    match round {
        Round::Heats => RoundDto::Heats,
        Round::Final => RoundDto::Final,
        Round::Bracket => RoundDto::Bracket,
    }
}

pub(super) fn profile_ref(id: &str, name: &str) -> ProfileRef {
    ProfileRef {
        id: id.to_owned(),
        name: name.to_owned(),
    }
}

/// A reaction time in ms, as the browsers get it.
pub(super) fn reaction_ms(time: Duration) -> u32 {
    u32::try_from(time.as_millis()).unwrap_or(u32::MAX)
}

pub(super) fn empty_standing(lane: usize) -> StandingDto {
    StandingDto {
        lane,
        laps: 0,
        last_lap_ms: None,
        best_lap_ms: None,
        finished: false,
        gap: None,
        fuel: None,
        tires: None,
        penalty_ms: 0,
        recent_laps_ms: Vec::new(),
        timed_laps: 0,
        laps_off_pace: Vec::new(),
        best_lap_number: None,
        previous_best_lap_ms: None,
        laps_deducted: 0,
        disqualified: false,
        stop_and_go: None,
        pit_stops: 0,
        pit_stops_open: None,
        next_change: None,
        consistency: None,
        knocked_out: None,
        in_danger: false,
        metre_lap: None,
        best_sectors_ms: Vec::new(),
        lap_clock: None,
        reaction_ms: None,
        best_reaction: false,
        reaction_at_ms: None,
    }
}

/// `standing` with what the race views' ghost needs: the sector times of
/// its best lap among `laps` (as timed, the first of its time), and the
/// lap under way on track lane `lane` at `now`, if the driver is on one;
/// none unless the run is `running` (a pass during a pause starts none
/// the ghost could time).
pub(super) fn with_ghost(
    standing: StandingDto,
    timing: &LapTiming,
    driver: lap_timing::Driver,
    laps: &[Duration],
    lane: Option<usize>,
    (now, running): (Timestamp, bool),
) -> StandingDto {
    let best = standing.best_lap_ms;
    let best_sectors_ms = laps
        .iter()
        .position(|lap| Some(saturating_millis(*lap)) == best)
        .map_or_else(Vec::new, |index| {
            let sectors = timing.sectors_of(driver, index + 1);
            sectors
                .into_iter()
                .map(|sector| sector.map(saturating_millis))
                .collect()
        });
    let lap_clock = lane.map(|lane| {
        let clock = timing.lap_clock(lane, driver, now);
        let (running_ms, splits_ms) = match clock.running {
            Some(lap) if running => (
                Some(saturating_millis(lap)),
                clock
                    .splits
                    .into_iter()
                    .map(|split| split.map(saturating_millis))
                    .collect(),
            ),
            _ => (None, Vec::new()),
        };
        LapClockDto {
            running_ms,
            splits_ms,
            last_whole: clock.last_whole,
        }
    });
    StandingDto {
        best_sectors_ms,
        lap_clock,
        ..standing
    }
}

/// `standing` of a race with the lap under way on track lane `lane`:
/// `running`, how long it has run at `now` as the race times it (none
/// while the race does not run), and while the sector timing follows the
/// same lap (from a pass at start/finish since the last pause or start)
/// the splits at its timing points.
pub(super) fn with_race_lap_clock(
    standing: StandingDto,
    timing: &LapTiming,
    (driver, lane): (lap_timing::Driver, usize),
    running: Option<Duration>,
    now: Timestamp,
) -> StandingDto {
    let clock = timing.lap_clock(lane, driver, now);
    let splits_ms = if running.is_some() && clock.running == running {
        clock
            .splits
            .into_iter()
            .map(|split| split.map(saturating_millis))
            .collect()
    } else {
        Vec::new()
    };
    StandingDto {
        lap_clock: Some(LapClockDto {
            running_ms: running.map(saturating_millis),
            splits_ms,
            last_whole: clock.last_whole,
        }),
        ..standing
    }
}

/// `standing` with how long its car has stood for a stop-and-go due.
pub(super) fn with_stand(standing: StandingDto, stand: Option<Duration>) -> StandingDto {
    StandingDto {
        stop_and_go: standing.stop_and_go.map(|due| StopAndGoDto {
            stand_ms: stand.map(saturating_millis),
            ..due
        }),
        ..standing
    }
}

pub(super) fn penalty_dto(penalty: Penalty) -> PenaltyDto {
    match penalty {
        Penalty::Time(time) => PenaltyDto::Time {
            time_ms: saturating_millis(time),
        },
        Penalty::Laps(laps) => PenaltyDto::Laps { laps },
        Penalty::StopAndGo => PenaltyDto::StopAndGo,
        Penalty::Disqualified => PenaltyDto::Disqualified,
    }
}

/// The penalty for the race logic; `None` for no time or no laps.
pub(super) fn penalty_of(penalty: PenaltyDto) -> Option<Penalty> {
    match penalty {
        PenaltyDto::Time { time_ms: 0 } | PenaltyDto::Laps { laps: 0 } => None,
        PenaltyDto::Time { time_ms } => Some(Penalty::Time(Duration::from_millis(time_ms))),
        PenaltyDto::Laps { laps } => Some(Penalty::Laps(laps)),
        PenaltyDto::StopAndGo => Some(Penalty::StopAndGo),
        PenaltyDto::Disqualified => Some(Penalty::Disqualified),
    }
}

pub(super) fn result_penalty_status(status: PenaltyStatus) -> ResultPenaltyStatus {
    match status {
        PenaltyStatus::Active => ResultPenaltyStatus::Active,
        PenaltyStatus::Pending { .. } => ResultPenaltyStatus::Pending,
        PenaltyStatus::Served => ResultPenaltyStatus::Served,
        PenaltyStatus::Replaced => ResultPenaltyStatus::Replaced,
        PenaltyStatus::Revoked => ResultPenaltyStatus::Revoked,
    }
}

fn stop_and_go_dto(due: StopAndGoDue) -> StopAndGoDto {
    StopAndGoDto {
        laps_left: due.laps_left,
        stand_ms: None,
    }
}

/// `standing` with the recent laps, the number of timed laps, the number of
/// its best lap and the best lap before the last, from all of its lap
/// times in order. Those of the laps `off_pace` (counted from 1) say
/// nothing, so none of them is a best lap or compared with one; they are
/// named.
pub(super) fn with_laps(
    standing: StandingDto,
    laps: &[Duration],
    off_pace: &[usize],
) -> StandingDto {
    let times: Vec<u64> = laps.iter().copied().map(saturating_millis).collect();
    let at_pace: Vec<(usize, u64)> = (1..)
        .zip(times.iter().copied())
        .filter(|(number, _)| !off_pace.contains(number))
        .collect();
    let best = standing.best_lap_ms;
    let before_last = &at_pace[..at_pace.len().saturating_sub(1)];
    StandingDto {
        recent_laps_ms: times[times.len().saturating_sub(RECENT_LAPS)..].to_vec(),
        timed_laps: laps.len(),
        laps_off_pace: off_pace.to_vec(),
        best_lap_number: at_pace
            .iter()
            .find(|(_, time)| Some(*time) == best)
            .map(|&(number, _)| number),
        previous_best_lap_ms: before_last.iter().map(|&(_, time)| time).min(),
        ..standing
    }
}

/// [`with_laps`] of lane `lane` of `race`.
pub(super) fn with_race_laps(standing: StandingDto, race: &Race, lane: usize) -> StandingDto {
    with_laps(standing, &race.laps(lane), &race.laps_off_pace(lane))
}

pub(super) fn with_tires(standing: StandingDto, gauge: Option<TireGauge>) -> StandingDto {
    StandingDto {
        tires: gauge.map(tires_dto),
        ..standing
    }
}

pub(super) fn tires_dto(gauge: TireGauge) -> TiresDto {
    TiresDto {
        percent: gauge.level.clamp(0.0, 100.0).ceil() as u8,
        rain: gauge.tire_type == TireType::Rain,
        worn: gauge.worn,
        changing_ms: gauge.changing.map(saturating_millis),
        changes: gauge.changes,
        consumption: gauge.consumption.map(consumption_dto),
    }
}

fn consumption_dto(consumption: Consumption) -> ConsumptionDto {
    let last_lap = consumption.last_lap;
    ConsumptionDto {
        last_lap_permille: (last_lap.amount * 10.0)
            .round()
            .clamp(0.0, f64::from(u32::MAX)) as u32,
        thirst: match last_lap.thirst() {
            Thirst::Economical => ThirstDto::Economical,
            Thirst::Normal => ThirstDto::Normal,
            Thirst::Thirsty => ThirstDto::Thirsty,
        },
        laps_left: consumption.laps_left,
    }
}

pub(super) fn with_fuel(standing: StandingDto, gauge: Option<FuelGauge>) -> StandingDto {
    StandingDto {
        fuel: gauge.map(fuel_dto),
        ..standing
    }
}

pub(super) fn fuel_dto(gauge: FuelGauge) -> FuelDto {
    FuelDto {
        percent: gauge.level.clamp(0.0, 100.0).ceil() as u8,
        refuelling: gauge.refuelling,
        low: gauge.low,
        empty: gauge.empty,
        laps_left: gauge.laps_left,
        low_level: gauge.low_level.clamp(0.0, 100.0).round() as u8,
        consumption: gauge.consumption.map(consumption_dto),
    }
}

pub(super) fn standing_dto(standing: &Standing) -> StandingDto {
    StandingDto {
        lane: standing.lane,
        laps: standing.laps,
        last_lap_ms: standing.last_lap.map(saturating_millis),
        best_lap_ms: standing.best_lap.map(saturating_millis),
        finished: standing.finished,
        gap: standing.gap.map(|gap| match gap {
            Gap::Laps(laps) => GapDto::Laps { laps },
            Gap::Time(time) => GapDto::Time {
                ms: saturating_millis(time),
            },
        }),
        fuel: None,
        tires: None,
        penalty_ms: saturating_millis(standing.penalty),
        recent_laps_ms: Vec::new(),
        timed_laps: 0,
        laps_off_pace: Vec::new(),
        best_lap_number: None,
        previous_best_lap_ms: None,
        laps_deducted: standing.laps_deducted,
        disqualified: standing.disqualified,
        stop_and_go: standing.stop_and_go.map(stop_and_go_dto),
        pit_stops: 0,
        pit_stops_open: None,
        next_change: None,
        consistency: standing.consistency.map(|consistency| {
            ConsistencyDto::new(
                consistency.spread,
                standing.penalty,
                consistency.last_off_mean_ms,
            )
        }),
        knocked_out: standing.knocked_out.map(|out| KnockedOutDto {
            lap: out.laps,
            at_ms: saturating_millis(out.clock),
        }),
        in_danger: standing.in_danger,
        metre_lap: standing.metre_lap,
        best_sectors_ms: Vec::new(),
        lap_clock: None,
        reaction_ms: None,
        best_reaction: false,
        reaction_at_ms: None,
    }
}

pub(super) fn mode(mode: RaceMode) -> Mode {
    match mode {
        RaceMode::Laps(laps) => Mode::Laps { laps },
        RaceMode::Time(duration) => Mode::Time {
            duration_ms: saturating_millis(duration),
        },
    }
}

/// A qualifying's event for the browsers. Participants are named by their
/// row of the qualifying standings. `None` for an event the browsers are
/// not told of.
pub(super) fn qualifying_announcement_dto(
    event: QualifyingAnnouncement,
    qualifying: &Qualifying,
    qualifiers: &Qualifiers,
) -> Option<AnnouncementDto> {
    let lane = |participant| qualifiers.row_now(qualifying, participant);
    let named = |participant| qualifiers.entry(participant)?.driver.clone();
    Some(match event {
        QualifyingAnnouncement::Started => AnnouncementDto::RaceStarted,
        QualifyingAnnouncement::Restarted => AnnouncementDto::RaceRestarted,
        QualifyingAnnouncement::Paused => AnnouncementDto::RacePaused,
        QualifyingAnnouncement::Resumed => AnnouncementDto::RaceResumed,
        QualifyingAnnouncement::Discarded => AnnouncementDto::RaceDiscarded,
        QualifyingAnnouncement::FastestLap { participant, time } => AnnouncementDto::FastestLap {
            lane: lane(participant)?,
            time_ms: saturating_millis(time),
        },
        QualifyingAnnouncement::RunOver {
            participant,
            position,
        } => AnnouncementDto::QualifyingRunOver {
            lane: lane(participant)?,
            position,
        },
        QualifyingAnnouncement::GroupOver { run, leader } => AnnouncementDto::QualifyingGroupOver {
            group: run + 1,
            leader: leader.and_then(named),
        },
        // Whoever is on pole may not be on the track now.
        QualifyingAnnouncement::Over { pole } if qualifiers.by_run() => {
            AnnouncementDto::MeetingOver {
                winner: pole.and_then(named),
            }
        }
        QualifyingAnnouncement::Over { pole } => AnnouncementDto::RaceOver {
            winner: pole.and_then(lane),
        },
    })
}

/// The event for the browsers; `lane` turns the race's lanes into track
/// lanes. `None` for an event the browsers are not told of.
pub(super) fn announcement_dto(
    event: Announcement,
    lane: &dyn Fn(usize) -> usize,
) -> Option<AnnouncementDto> {
    Some(match event {
        Announcement::RaceStarted => AnnouncementDto::RaceStarted,
        Announcement::RaceRestarted => AnnouncementDto::RaceRestarted,
        Announcement::RacePaused => AnnouncementDto::RacePaused,
        Announcement::RaceResumed => AnnouncementDto::RaceResumed,
        Announcement::RaceDiscarded => AnnouncementDto::RaceDiscarded,
        Announcement::TimeUp => AnnouncementDto::TimeUp,
        Announcement::RaceOver { winner } => AnnouncementDto::RaceOver {
            winner: winner.map(lane),
        },
        Announcement::LapCompleted { lane: l, lap, time } => AnnouncementDto::LapCompleted {
            lane: lane(l),
            lap,
            time_ms: saturating_millis(time),
        },
        Announcement::PersonalBest { lane: l, time } => AnnouncementDto::PersonalBest {
            lane: lane(l),
            time_ms: saturating_millis(time),
        },
        Announcement::FastestLap { lane: l, time } => AnnouncementDto::FastestLap {
            lane: lane(l),
            time_ms: saturating_millis(time),
        },
        Announcement::LeadChange { lane: l } => AnnouncementDto::LeadChange { lane: lane(l) },
        Announcement::FinalLap { lane: l } => AnnouncementDto::FinalLap { lane: lane(l) },
        Announcement::Finished { lane: l, position } => AnnouncementDto::Finished {
            lane: lane(l),
            position,
        },
        Announcement::FuelLow { lane: l, percent } => AnnouncementDto::FuelLow {
            lane: lane(l),
            percent,
        },
        Announcement::FuelEmpty { lane: l, .. } => AnnouncementDto::FuelEmpty { lane: lane(l) },
        Announcement::TiresLow { lane: l, percent } => AnnouncementDto::TiresLow {
            lane: lane(l),
            percent,
        },
        Announcement::TiresWorn { lane: l } => AnnouncementDto::TiresWorn { lane: lane(l) },
        Announcement::TiresChanged { lane: l, rain, .. } => AnnouncementDto::TiresChanged {
            lane: lane(l),
            rain,
        },
        Announcement::WeatherWarning { rain, within, .. } => {
            let in_ms = saturating_millis(within);
            if rain {
                AnnouncementDto::RainComing { in_ms }
            } else {
                AnnouncementDto::RainEnding { in_ms }
            }
        }
        Announcement::WeatherChanged { rain: true, .. } => AnnouncementDto::RainStarted,
        Announcement::WeatherChanged { rain: false, .. } => AnnouncementDto::RainStopped,
        Announcement::KnockoutWarning { lane: l, .. } => {
            AnnouncementDto::KnockoutWarning { lane: lane(l) }
        }
        Announcement::KnockedOut { lane: l, .. } => AnnouncementDto::KnockedOut { lane: lane(l) },
    })
}

pub(super) fn status(state: RaceState) -> RaceStatus {
    match state {
        RaceState::Running => RaceStatus::Running,
        RaceState::Paused => RaceStatus::Paused,
        RaceState::TimeUp => RaceStatus::MetreLaps,
        RaceState::Over => RaceStatus::Over,
    }
}
