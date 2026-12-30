//! Which results count for a race day of which one was deleted: that is
//! decided where they were driven. A deletion elsewhere counts there only.

use super::{Planner, TakeOverError, runs};
use crate::evening::EveningId;
use crate::identity::{ChangedWhere, content_hash};
use crate::results::ResultId;
use crate::series_package::{DayContent, Item};
use crate::uuids::Uuid;

/// Both states of a race day, with the results that count after all.
pub(super) struct Counted {
    /// What is here, with those of there.
    pub whole: DayContent,
    /// What is there, with those of here.
    pub there: DayContent,
    /// How many deleted there go on counting here.
    pub still: usize,
}

/// Where a result was driven.
enum Driven {
    Here,
    /// Where the package was written.
    There,
    Elsewhere,
}

impl Planner<'_> {
    /// The race day `id`, which is `now` here and `there` in the package as
    /// `item`, both in the names of here.
    pub(super) fn counted(
        &self,
        id: EveningId,
        item: &Item<DayContent>,
        now: &DayContent,
        there: &DayContent,
    ) -> Result<Counted, TakeOverError> {
        let mut counted = Counted {
            whole: now.clone(),
            there: there.clone(),
            still: 0,
        };
        if (now.race, now.qualifying) == (there.race, there.qualifying) {
            return Ok(counted);
        }
        let hash = content_hash(now);
        let versions = &item.versions;
        // An old package decides nothing any more.
        let newer = self.db.is_newer_here(id, &hash, versions)?;
        let changed = self
            .db
            .changed_where(id, &hash, versions, &content_hash(there));
        let went_on = changed? == ChangedWhere::There;
        let Counted {
            whole,
            there,
            still,
        } = &mut counted;
        for (ours, whole, theirs) in [
            (now.race, &mut whole.race, &mut there.race),
            (now.qualifying, &mut whole.qualifying, &mut there.qualifying),
        ] {
            if ours == *theirs {
                continue;
            }
            let Some(ours) = ours else {
                // The place of a result deleted here is empty, and so is that
                // of one deleted where the day came from; no later state says
                // that it counts again.
                *whole = theirs.filter(|uuid| {
                    self.back.contains(uuid) || !newer && self.driven_there.contains(uuid)
                });
                continue;
            };
            if self.has_result(ours) {
                continue;
            }
            let Some((driven, run)) = self.driven(ours)? else {
                continue;
            };
            // Else the section may have been driven anew.
            let known = runs(&item.content).any(|of| *of == run);
            let keeps = match driven {
                // One assigned by hand is of no section.
                Driven::Here => known || went_on && theirs.is_none(),
                Driven::Elsewhere => known,
                Driven::There => false,
            };
            if keeps {
                *theirs = Some(ours);
                *still += 1;
            } else if matches!(driven, Driven::There) && known && !newer {
                *whole = *theirs;
            }
        }
        Ok(counted)
    }

    /// Whether the package has the result `uuid` of here.
    fn has_result(&self, uuid: Uuid) -> bool {
        let mut results = self.package.results.iter();
        results.any(|item| self.names.here(item.uuid) == uuid)
    }

    /// Where the result `uuid` was driven, and its run; `None` if nobody
    /// knows.
    fn driven(&self, uuid: Uuid) -> Result<Option<(Driven, String)>, TakeOverError> {
        let Some(id) = self.db.item_of_uuid::<ResultId>(uuid)? else {
            return Ok(None);
        };
        let Some(saved) = self.db.result(id)? else {
            return Ok(None);
        };
        let driven = match saved.result.track.uuid {
            _ if !saved.imported => Driven::Here,
            Some(track) if self.package.has_track_of_writer(track) => Driven::There,
            Some(_) => Driven::Elsewhere,
            None => return Ok(None),
        };
        Ok(Some((driven, saved.run)))
    }
}
