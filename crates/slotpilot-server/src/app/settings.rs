//! What administrators set for every page: what the displays speak, the
//! theme of each area, the race views and presets of packages, and the
//! plugins' logs.

use super::*;

impl App {
    /// Reads the speech settings from the database.
    pub(super) fn load_speech_settings(&self) {
        let settings = self.roster.db().speech_settings().unwrap_or_else(|error| {
            tracing::error!("cannot read the speech settings: {error}");
            SpeechSettings::default()
        });
        *self.speech.lock_or_recover() = settings;
    }

    /// What the displays speak.
    pub fn speech_settings(&self) -> SpeechSettings {
        self.speech.lock_or_recover().clone()
    }

    /// Changes what the displays speak, keeps it in the database and tells
    /// every browser.
    pub fn set_speech_settings(
        &self,
        settings: SpeechSettings,
    ) -> Result<(), slotpilot_store::DbError> {
        self.roster.db().set_speech_settings(&settings)?;
        *self.speech.lock_or_recover() = settings;
        self.publish();
        Ok(())
    }

    /// Asks `read` from now on for the voices that can speak.
    pub fn follow_voices(&self, read: impl Fn() -> Vec<Voice> + Send + Sync + 'static) {
        *self.read_voices.lock_or_recover() = Some(Box::new(read));
        self.refresh_voices();
    }

    /// Reads which voices can speak, and tells every display if that
    /// changed: after a voice was installed or deleted, and now and then,
    /// since voices may be put into their folder by hand.
    pub fn refresh_voices(&self) {
        let read = self.read_voices.lock_or_recover();
        let Some(read) = read.as_ref() else {
            return;
        };
        let voices = read();
        let changed = {
            let mut current = self.voices.lock_or_recover();
            let changed = *current != voices;
            *current = voices;
            changed
        };
        if changed {
            self.publish_status();
        }
    }

    /// The extension packages of the data folder.
    pub fn extensions(&self) -> &Extensions {
        &self.extensions
    }

    /// Reads the theme chosen per area from the database; the look
    /// changes.
    pub(super) fn load_appearance(&self) {
        let chosen = self.roster.db().appearance().unwrap_or_else(|error| {
            tracing::error!("cannot read the theme chosen per area: {error}");
            Appearance::default()
        });
        let mut notice = self.appearance.lock_or_recover();
        notice.display = chosen.display;
        notice.interface = chosen.interface;
        notice.revision += 1;
    }

    /// The theme chosen per area, with the revision of the look.
    pub fn appearance(&self) -> AppearanceNotice {
        self.appearance.lock_or_recover().clone()
    }

    /// Chooses the theme of each area (`None`: the standard), keeps it in
    /// the database and tells every page. The caller checks that each
    /// theme is there and usable; `check` runs while the choice is held,
    /// so no other change of the choice comes between.
    pub fn set_appearance<E>(
        &self,
        chosen: Appearance,
        check: impl FnOnce(&Appearance) -> Result<(), E>,
    ) -> Result<AppearanceNotice, E>
    where
        E: From<slotpilot_store::DbError>,
    {
        let notice = {
            let mut notice = self.appearance.lock_or_recover();
            check(&chosen)?;
            self.roster.db().set_appearance(&chosen)?;
            notice.display = chosen.display;
            notice.interface = chosen.interface;
            notice.revision += 1;
            notice.clone()
        };
        self.publish_status();
        Ok(notice)
    }

    /// The look changed through the service: a theme was uploaded or
    /// changed. Every page loads it again.
    pub fn themes_changed(&self) {
        self.appearance.lock_or_recover().revision += 1;
        self.publish_status();
    }

    /// The package `id` was deleted: the areas that use one of its themes
    /// (`<id>/<part>`) get the standard, and every page loads the look
    /// again.
    pub fn package_deleted(&self, id: &str) -> Result<(), slotpilot_store::DbError> {
        self.themes_gone(|theme| {
            theme
                .split_once('/')
                .is_some_and(|(package, _)| package == id)
        })
    }

    /// The part `id` (`<package>/<part>`) was removed from its package:
    /// the areas that use it as their theme get the standard, and every
    /// page loads the look again.
    pub fn part_removed(&self, id: &str) -> Result<(), slotpilot_store::DbError> {
        self.themes_gone(|theme| theme == id)
    }

    /// The themes `of_package` says were removed: the areas that use one
    /// get the standard, and every page loads the look again.
    fn themes_gone(
        &self,
        of_package: impl Fn(&str) -> bool,
    ) -> Result<(), slotpilot_store::DbError> {
        {
            let mut notice = self.appearance.lock_or_recover();
            let mut chosen = Appearance {
                display: notice.display.clone(),
                interface: notice.interface.clone(),
            };
            let mut used = false;
            for area in [&mut chosen.display, &mut chosen.interface] {
                if area.as_deref().is_some_and(&of_package) {
                    *area = None;
                    used = true;
                }
            }
            if used {
                self.roster.db().set_appearance(&chosen)?;
                notice.display = chosen.display;
                notice.interface = chosen.interface;
            }
            notice.revision += 1;
        }
        self.publish_status();
        Ok(())
    }

    /// The revision of the race views of packages: what `GET /api/views`
    /// gives changes whenever it changes.
    pub fn views_revision(&self) -> u64 {
        self.views_revision.load(Ordering::SeqCst)
    }

    /// The race views of packages changed through the service: a layout
    /// made, changed or switched on or off, a package uploaded or deleted,
    /// a backup restored. Every display loads them again.
    pub fn views_changed(&self) {
        self.views_revision.fetch_add(1, Ordering::SeqCst);
        self.publish_status();
    }

    /// The revision of the presets of race views: what `GET /api/presets`
    /// gives changes whenever it changes.
    pub fn presets_revision(&self) -> u64 {
        self.presets_revision.load(Ordering::SeqCst)
    }

    /// A preset was made, changed or deleted: every page with the menu
    /// loads the presets again, for those shown there.
    pub fn presets_changed(&self) {
        self.presets_revision.fetch_add(1, Ordering::SeqCst);
        self.publish_status();
    }

    /// The revision of the drivers, teams and cars.
    pub fn roster_revision(&self) -> u64 {
        self.roster_revision.load(Ordering::SeqCst)
    }

    /// A driver, team or car was made, changed or deleted: lanes and the
    /// drivers of a race in heats show it, and race control's setup loads
    /// what there is to choose from again.
    pub fn roster_changed(&self) {
        self.refresh_lanes();
        self.roster_revision.fetch_add(1, Ordering::SeqCst);
        self.publish_status();
    }

    /// The log of each plugin.
    pub fn plugin_logs(&self) -> &PluginLogs {
        &self.plugin_logs
    }
}
