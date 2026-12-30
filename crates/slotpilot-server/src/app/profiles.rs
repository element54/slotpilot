//! The profile files: choosing and changing them, and the logos of the
//! track profiles.

use slotpilot_store::fun_facts::one_scale;
use slotpilot_store::{LaneLengths, OwnTracks, SharedTracks};

use super::*;
use crate::session::lane_lengths_mm;

/// The ids of the chosen track and race profile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chosen {
    pub track: String,
    pub race: String,
}

impl App {
    /// The profile files, for reading.
    pub fn profile_dir(&self) -> &ProfileDir {
        &self.profile_dir
    }

    /// How long the lanes of every track profile are, as its files have it.
    pub fn lane_lengths(&self) -> LaneLengths {
        let tracks = self.profile_dir.load().tracks.into_iter();
        tracks
            .map(|track| (track.id.clone(), lane_lengths_mm(&track)))
            .collect()
    }

    /// The scale of the cars, if every race profile and car that has one has
    /// the same.
    pub fn car_scale(&self) -> Option<u32> {
        let races = self.profile_dir.load().races.into_iter();
        let cars = self.roster().db().cars();
        let cars = cars.inspect_err(|error| tracing::error!("{error}"));
        let cars = cars.unwrap_or_default().into_iter();
        one_scale(
            races
                .map(|race| race.scale)
                .chain(cars.map(|car| car.scale)),
        )
    }

    /// Changes profile files with `work`, which is told which profiles are
    /// chosen; nothing else can choose or change profiles meanwhile. If it
    /// worked, the session gets the profiles as the files now have them:
    /// at once in setup, else at the next return to setup, since profiles
    /// never change during a race.
    pub fn change_profiles<T, E>(
        &self,
        work: impl FnOnce(&ProfileDir, &Chosen) -> Result<T, E>,
    ) -> Result<T, E> {
        let mut session = self.session();
        let (track, race) = session.chosen_profiles();
        let chosen = Chosen {
            track: track.to_owned(),
            race: race.to_owned(),
        };
        let result = work(&self.profile_dir, &chosen)?;
        self.profiles_changed.store(true, Ordering::SeqCst);
        self.read_own_tracks(&self.profile_dir.load());
        self.apply_changed_profiles(&mut session);
        // A logo may have changed during a run too.
        self.read_track_logos(&mut session);
        drop(session);
        self.note_profiles();
        self.publish();
        Ok(result)
    }

    /// Reads the profile files into the session if they changed and the
    /// session is in setup.
    pub(super) fn apply_changed_profiles(&self, session: &mut Session) {
        if session.in_setup() && self.profiles_changed.swap(false, Ordering::SeqCst) {
            let profiles = self.profile_dir.load();
            report_problems(&profiles);
            if let Err(error) = session.set_profiles(profiles.tracks, profiles.races) {
                tracing::error!("cannot use the changed profiles: {error:?}");
            }
            self.read_track_logos(session);
        }
    }

    /// The track profiles as they are now, to find the one a saved result
    /// belongs to.
    pub fn own_tracks(&self) -> &SharedTracks {
        &self.own_tracks
    }

    /// Takes them from `profiles`, whenever the files may have changed. By
    /// what else the race profiles are known is in the database, so that is
    /// read by [`Self::note_profiles`] after it.
    pub(super) fn read_own_tracks(&self, profiles: &Profiles) {
        let aliases = self.own_tracks.now().aliases().clone();
        let own = OwnTracks::of(&profiles.tracks);
        self.own_tracks
            .set(own.with_races(&profiles.races, aliases));
    }

    /// Notes the profiles in the database: a track of another installation
    /// that has a profile here now is that one, and one nothing is on any
    /// more is forgotten. Whenever the files may have changed, and never
    /// with the session locked.
    pub(super) fn note_profiles(&self) {
        let logos = self.roster.photos().foreign_tracks();
        let profiles = self.profile_dir.load();
        let noted = self.roster.db().note_profiles(&profiles, &logos);
        let aliases = self.roster.db().profile_aliases();
        match aliases {
            Ok(aliases) => {
                let own = OwnTracks::of(&profiles.tracks);
                self.own_tracks
                    .set(own.with_races(&profiles.races, aliases));
            }
            Err(error) => tracing::error!("cannot read the race profiles of others: {error}"),
        }
        if let Err(error) = noted {
            tracing::error!("cannot note the profiles: {error}");
        }
        self.forget_unused_tracks();
    }

    /// Forgets what is known of the tracks of other installations that no
    /// race day and no result is on any more.
    pub fn forget_unused_tracks(&self) {
        let logos = self.roster.photos().foreign_tracks();
        let forgotten = self.roster.db().forget_unused_foreign_tracks(&logos);
        if let Err(error) = forgotten {
            tracing::error!("cannot forget the tracks no longer used: {error}");
        }
    }

    /// Tells the session where the logos of its track profiles are served.
    /// They are files beside the profiles, so this is done whenever those
    /// may have changed, not for each snapshot.
    pub(super) fn read_track_logos(&self, session: &mut Session) {
        let logos = session.track_ids().into_iter().filter_map(|id| {
            let address = track_logo_url(&self.profile_dir, &id)?;
            Some((id, address))
        });
        session.set_track_logos(logos.collect());
    }

    /// Shows changed logos of track profiles, also during a run: they
    /// decide nothing.
    pub fn track_logos_changed(&self) {
        self.read_track_logos(&mut self.session());
        self.publish();
    }

    /// Where the logo of a track is served: of the track profile `own` if
    /// it is one of here, else of that of another installation `foreign`;
    /// `None` without one.
    pub fn track_logo(&self, own: Option<&str>, foreign: Option<Uuid>) -> Option<String> {
        match own {
            Some(own) => track_logo_url(&self.profile_dir, own),
            None => foreign_track_logo_url(&self.roster.photos().foreign_tracks(), foreign?),
        }
    }

    /// Where the logo of the chosen track profile is served, with its
    /// version, as the snapshot's `track.logo` gives it; `None` without
    /// one.
    pub fn chosen_track_logo(&self) -> Option<String> {
        let track = self.session().chosen_profiles().0.to_owned();
        track_logo_url(&self.profile_dir, &track)
    }
}

pub fn report_problems(profiles: &Profiles) {
    for problem in &profiles.problems {
        tracing::warn!(
            "skipping profile {}: {}",
            problem.path.display(),
            problem.message
        );
    }
}
