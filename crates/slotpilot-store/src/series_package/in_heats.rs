//! Races in heats in the package of a series.
//!
//! The overall result and the standings after a heat only follow from the
//! heats ([`crate::overall`]). A penalty in one heat therefore changes
//! several results of the run, but only one of them was changed by somebody.
//! So the versions of a result go by what it is without what follows
//! ([`given`]): two clubs that each changed another heat have no conflict in
//! the overall result. What follows is worked out anew from the heats that
//! are here then ([`settle_run`]).

use std::collections::HashMap;

use super::ResultContent;
use super::differences::ResultState;
use super::document::{DocumentNames, Named, map_ids, number};
use super::here::sha256;
use crate::overall::{follows_heats, settle_heats, without_what_follows};
use crate::results::{RaceResult, ResultKind};
use crate::uuids::Uuid;

/// Who a number of a document is, on every document of a run: by the UUID,
/// or if nobody knows it any more by the name.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Whom {
    Known(Uuid),
    Called(String),
}

/// What `document` calls its drivers, cars and teams, by their numbers.
pub(super) fn called(document: &RaceResult) -> HashMap<(Named, i64), String> {
    let mut called = HashMap::new();
    let mut call = |named, number, name: &String| {
        called
            .entry((named, number))
            .or_insert_with(|| name.clone());
    };
    for entry in document.entries.iter().chain(&document.standings_after) {
        for driver in entry.driver.iter().chain(&entry.drivers) {
            call(Named::Driver, driver.id, &driver.name);
        }
        let of_runs = entry.runs.iter().filter_map(|run| run.car.as_ref());
        for car in entry.car.iter().chain(of_runs) {
            call(Named::Car, car.id, &car.name);
        }
        if let Some(team) = &entry.team
            && let Some(id) = team.id
        {
            call(Named::Team, id, &team.name);
        }
    }
    called
}

/// Who the numbers of the document of `state` are.
fn whom(state: &ResultState) -> impl Fn(Named, i64) -> Whom {
    let called = called(&state.document);
    let content = state.content.clone();
    move |named, number| {
        let index = usize::try_from(number - 1).ok();
        let known = index.and_then(|index| content.list(named).get(index).copied().flatten());
        known.map_or_else(
            || Whom::Called(called.get(&(named, number)).cloned().unwrap_or_default()),
            Whom::Known,
        )
    }
}

/// `content` with the numbers of `document`, whose ids `who` knows.
fn numbered(
    content: &ResultContent,
    document: &mut RaceResult,
    who: impl Fn(Named, i64) -> Option<Uuid>,
) -> ResultContent {
    let DocumentNames {
        drivers,
        cars,
        teams,
    } = number(document, who);
    ResultContent {
        drivers,
        cars,
        teams,
        sha256: sha256(document.to_json().as_bytes()),
        ..content.clone()
    }
}

/// What the versions of a result go by: all of it, but for what only
/// follows from the heats of its run.
pub(super) fn given(content: &ResultContent, document: &RaceResult) -> ResultContent {
    if !follows_heats(document) {
        return content.clone();
    }
    let state = ResultState {
        content: content.clone(),
        document: without_what_follows(document),
    };
    let whom = whom(&state);
    let mut document = state.document.clone();
    if document.kind == ResultKind::Meeting {
        let who = |entry: &crate::results::ResultEntry| {
            let driver = entry.driver.as_ref();
            (
                driver.map(|driver| whom(Named::Driver, driver.id)),
                entry.seed,
            )
        };
        document.entries.sort_by_cached_key(who);
    }
    numbered(content, &mut document, |named, id| match whom(named, id) {
        Whom::Known(uuid) => Some(uuid),
        Whom::Called(_) => None,
    })
}

/// A result of a run: here before, in the package, and which of them is here
/// then; both name whom they do here.
pub(super) struct OfRun {
    pub ours: Option<ResultState>,
    pub theirs: Option<ResultState>,
    /// `None`: neither.
    pub taken: Option<bool>,
}

/// What each of `results`, those of one run, is once what follows from its
/// heats is worked out from the heats here then; `None` where it is just the
/// one taken.
pub(super) fn settle_run(results: &[OfRun]) -> Vec<Option<ResultState>> {
    let mut ids: HashMap<(Named, Whom), i64> = HashMap::new();
    let mut uuids: HashMap<(Named, i64), Uuid> = HashMap::new();
    let mut as_one = |state: &ResultState| {
        let whom = whom(state);
        let mut document = state.document.clone();
        map_ids(&mut document, &mut |named, number| {
            if number == 0 {
                return 0;
            }
            let who = whom(named, number);
            let next = ids.len() as i64 + 1;
            let id = *ids.entry((named, who.clone())).or_insert(next);
            if let Whom::Known(uuid) = who {
                uuids.insert((named, id), uuid);
            }
            id
        });
        document
    };
    let sides: Vec<_> = results
        .iter()
        .map(|result| {
            let ours = result.ours.as_ref().map(&mut as_one);
            (ours, result.theirs.as_ref().map(&mut as_one))
        })
        .collect();
    let one = |index: usize| {
        let (ours, theirs) = &sides[index];
        let side = if results[index].taken? { theirs } else { ours };
        side.clone().map(|document| (index, document))
    };
    let (places, before): (Vec<usize>, Vec<RaceResult>) =
        (0..results.len()).filter_map(one).unzip();
    let mut run = before.clone();
    let ours: Vec<RaceResult> = sides.iter().filter_map(|(ours, _)| ours.clone()).collect();
    let theirs: Vec<RaceResult> = sides
        .iter()
        .filter_map(|(_, theirs)| theirs.clone())
        .collect();
    settle_heats(&mut run, &ours, &theirs);

    let mut settled: Vec<Option<ResultState>> = results.iter().map(|_| None).collect();
    for ((index, before), mut document) in places.into_iter().zip(before).zip(run) {
        if document == before {
            continue;
        }
        let OfRun {
            ours,
            theirs,
            taken,
        } = &results[index];
        let Some(state) = (if *taken == Some(true) { theirs } else { ours }) else {
            continue;
        };
        let who = |named, id| uuids.get(&(named, id)).copied();
        let content = numbered(&state.content, &mut document, who);
        settled[index] = Some(ResultState { content, document });
    }
    settled
}
