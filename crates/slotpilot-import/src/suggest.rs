//! What to make of a name: a proposal with its reasons. The user decides.

use std::collections::{HashMap, HashSet};

use crate::model::{Model, RunKind};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = ImportNameRole))]
#[serde(rename_all = "snake_case")]
pub enum Role {
    #[default]
    Driver,
    Team,
    LeaveOut,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Suggestion {
    pub role: Role,
    /// Why, the reasons for the role first.
    pub hints: Vec<Hint>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = ImportNameHint))]
#[serde(rename_all = "snake_case")]
pub enum Hint {
    /// A stand-in like "Practice 1" or "Driver 2", not somebody's name.
    Placeholder,
    /// A word in it that teams have, like "Team" or "Racing".
    TeamWord,
    /// Another name differs only in the number at the end.
    Numbered,
    /// It raced only on days on which several others looked like teams.
    AmongTeams,
    /// Only results or laps name it.
    NotListed,
    /// It drove in no race, only on its own.
    NoRaces,
    /// There is nothing it drove.
    NeverDrove,
}

/// Whole words that stand for whoever is on a lane, in English and German.
const PLACEHOLDERS: [&str; 19] = [
    "bahn",
    "car",
    "default",
    "driver",
    "fahrer",
    "gast",
    "guest",
    "lane",
    "player",
    "practice",
    "spieler",
    "spur",
    "test",
    "tester",
    "testfahrer",
    "training",
    "unbekannt",
    "unknown",
    "auto",
];

/// Whole words that teams have in their name.
const TEAM_WORDS: [&str; 17] = [
    "club",
    "crew",
    "motorsport",
    "motorsports",
    "racer",
    "racers",
    "racing",
    "rennteam",
    "rennstall",
    "scuderia",
    "slotracing",
    "squad",
    "team",
    "teams",
    "treiber",
    "verein",
    "ev",
];

/// Whether `name` only stands in for whoever is on a lane, like "Guest 2"
/// or "Unknown".
pub fn is_placeholder(name: &str) -> bool {
    only_placeholders(&words(name).0)
}

fn only_placeholders(words: &[String]) -> bool {
    !words.is_empty() && words.iter().all(|w| PLACEHOLDERS.contains(&w.as_str()))
}

pub(crate) fn suggest(model: &mut Model) {
    let words: Vec<(Vec<String>, Option<u32>)> =
        model.names.iter().map(|name| words(&name.name)).collect();
    let mut siblings: HashMap<&[String], usize> = HashMap::new();
    for (words, number) in &words {
        if number.is_some() {
            *siblings.entry(words).or_default() += 1;
        }
    }
    let mut found: Vec<Suggestion> = Vec::new();
    for (words, number) in &words {
        let any = |list: &[&str]| words.iter().any(|word| list.contains(&word.as_str()));
        let mut suggestion = Suggestion::default();
        if only_placeholders(words) {
            suggestion.role = Role::LeaveOut;
            suggestion.hints.push(Hint::Placeholder);
        } else {
            if any(&TEAM_WORDS) {
                suggestion.hints.push(Hint::TeamWord);
            }
            if number.is_some() && siblings[words.as_slice()] > 1 {
                suggestion.hints.push(Hint::Numbered);
            }
            if !suggestion.hints.is_empty() {
                suggestion.role = Role::Team;
            }
        }
        found.push(suggestion);
    }
    for name in among_teams(model, &found) {
        found[name].role = Role::Team;
        found[name].hints.push(Hint::AmongTeams);
    }
    for (name, mut suggestion) in model.names.iter_mut().zip(found) {
        if !name.listed {
            suggestion.hints.push(Hint::NotListed);
        }
        match (name.starts, name.days) {
            (0, None) => suggestion.hints.push(Hint::NeverDrove),
            (0, Some(_)) => suggestion.hints.push(Hint::NoRaces),
            _ => {}
        }
        name.suggestion = suggestion;
    }
}

/// Words in lower case and the number at the end, if there is one.
fn words(name: &str) -> (Vec<String>, Option<u32>) {
    let lower = name.to_lowercase();
    let mut words: Vec<String> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect();
    let number = words.last().and_then(|word| word.parse().ok());
    if number.is_some() {
        words.pop();
    }
    (words, number)
}

/// Names not yet taken for teams that only ever raced on days on which
/// several others looked like teams: a team event. One such name alone may
/// be a joke among friends.
fn among_teams(model: &Model, found: &[Suggestion]) -> Vec<usize> {
    let places: HashMap<&str, usize> = model
        .names
        .iter()
        .enumerate()
        .map(|(i, name)| (name.name.as_str(), i))
        .collect();
    let mut days: HashMap<_, HashSet<usize>> = HashMap::new();
    for race in &model.races {
        let lines = race.entries.iter().filter(|e| e.kind == RunKind::Race);
        let of = lines.filter_map(|e| places.get(e.name.as_deref()?).copied());
        days.entry(race.ended_at.date()).or_default().extend(of);
    }
    let mut at_team_events = HashSet::new();
    let mut at_others = HashSet::new();
    for of in days.values() {
        let teams = of.iter().filter(|&&name| found[name].role == Role::Team);
        if teams.count() > 1 {
            at_team_events.extend(of);
        } else {
            at_others.extend(of);
        }
    }
    let mut names: Vec<usize> = at_team_events.difference(&at_others).copied().collect();
    names.retain(|&name| found[name].role == Role::Driver);
    names.sort_unstable();
    names
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{race, with_names};
    use Hint::*;

    fn suggested(model: &mut Model) -> Vec<(Role, Vec<Hint>)> {
        suggest(model);
        let suggestions = model.names.iter().map(|name| name.suggestion.clone());
        suggestions.map(|s| (s.role, s.hints)).collect()
    }

    #[test]
    fn a_placeholder_is_nobodys_name() {
        for name in ["Guest 2", "Gast", "Unknown", "Fahrer 1", "TEST-DRIVER"] {
            assert!(is_placeholder(name), "{name}");
        }
        for name in ["", "7", "Zoë Ötting", "Zoë 7", "Team Zorb"] {
            assert!(!is_placeholder(name), "{name}");
        }
    }

    #[test]
    fn placeholders_teams_and_drivers_are_told_by_their_words() {
        let mut model = with_names(&[
            "Training 2",
            "Fahrer 1",
            "Test Driver",
            "Zoë Ötting",
            "Team Zorb",
            "Zorb Racing",
            "SC Zorb 1",
            "SC Zorb 2",
            "Zoë 7",
            "Steamer",
        ]);
        let roles: Vec<_> = suggested(&mut model)
            .into_iter()
            .map(|(r, h)| (r, h[0]))
            .collect();
        assert_eq!(
            roles,
            [
                (Role::LeaveOut, Placeholder),
                (Role::LeaveOut, Placeholder),
                (Role::LeaveOut, Placeholder),
                (Role::Driver, NeverDrove),
                (Role::Team, TeamWord),
                (Role::Team, TeamWord),
                (Role::Team, Numbered),
                (Role::Team, Numbered),
                (Role::Driver, NeverDrove),
                (Role::Driver, NeverDrove),
            ]
        );
    }

    #[test]
    fn who_only_came_to_team_events_is_a_team() {
        let mut model = with_names(&["Team Zorb", "Zorb Racing", "Moonlight", "Zoë", "Ulf"]);
        model.races = vec![
            // Nobody in the second race of that day looks like a team.
            race("20200101", &["Team Zorb", "Zorb Racing"]),
            race("20200101", &["Moonlight", "Zoë"]),
            // One such name does not make a team event.
            race("20200102", &["Team Zorb", "Ulf", "Zoë"]),
        ];
        let suggested = suggested(&mut model);
        assert!(suggested[2].1.contains(&AmongTeams));
        assert_eq!(suggested[2].0, Role::Team);
        assert_eq!(suggested[3].0, Role::Driver);
        assert_eq!(suggested[4].0, Role::Driver);
    }
}
