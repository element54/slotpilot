//! The approval of a package's plugins, what a replaced package keeps of
//! it, and switching parts off and on.

use serde_json::Value;

use super::error::ExtensionError;
use super::listing::Extensions;
use super::lock::write_lock;
use super::manifest::{Kind, is_valid_id, manifest_value, part_id, split_part_id};
use crate::db::Database;
use crate::extension_state::ApprovedPlugins;
use crate::plugin_file::{MoreRights, PluginRights};

/// The rights each plugin of the manifest `manifest` asks for, by its id
/// within the package, read leniently ([`PluginRights::peek`]), so that a
/// package with a problem has them as far as its manifest can be read: of
/// a plugin whose id is given twice, the first.
pub fn plugin_rights(manifest: &Value) -> ApprovedPlugins {
    let mut rights = ApprovedPlugins::new();
    for plugin in manifest
        .get(Kind::Plugin.list())
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let Some(id) = plugin
            .get("id")
            .and_then(Value::as_str)
            .filter(|id| is_valid_id(id))
        else {
            continue;
        };
        rights
            .entry(id.to_owned())
            .or_insert_with(|| PluginRights::peek(plugin));
    }
    rights
}

/// Why a package replaced by an upload lost its plugins' approval: what it
/// asks for beyond what was approved ([`Withdrawn::between`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Withdrawn {
    /// The plugins not approved before, by their ids `<package>/<part>`.
    pub new_plugins: Vec<String>,
    /// The plugins approved before that ask for more rights now, by their
    /// ids, with what more.
    pub more_rights: Vec<(String, MoreRights)>,
}

impl Withdrawn {
    /// What the plugins of the package `id`, asking for `asked`, ask for
    /// beyond those `approved`; `None` if nothing, so that the approval
    /// stays (a change of code only, or fewer plugins or rights).
    pub fn between(
        id: &str,
        approved: &ApprovedPlugins,
        asked: &ApprovedPlugins,
    ) -> Option<Withdrawn> {
        let mut withdrawn = Withdrawn {
            new_plugins: Vec::new(),
            more_rights: Vec::new(),
        };
        for (part, rights) in asked {
            match approved.get(part) {
                None => withdrawn.new_plugins.push(part_id(id, part)),
                Some(before) => {
                    if let Some(more) = rights.beyond(before) {
                        withdrawn.more_rights.push((part_id(id, part), more));
                    }
                }
            }
        }
        (!withdrawn.new_plugins.is_empty() || !withdrawn.more_rights.is_empty())
            .then_some(withdrawn)
    }
}

/// What became of the approval of the plugins of a package replaced by an
/// upload whose plugins were approved
/// ([`Uploaded::approval`](super::Uploaded::approval)).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApprovalOnReplace {
    /// It stays: no plugin is new and none asks for more rights.
    Kept,
    /// It was taken back: the plugins do not run until an administrator
    /// approves them again.
    Withdrawn(Withdrawn),
}

impl Extensions {
    /// Switches the part `id` (`<package>/<part>`) off or on, keeping it in
    /// `db` ([`crate::extension_state`]); also one of a package with a
    /// problem, as far as its manifest can be read. A part of a kind that
    /// cannot be switched ([`Kind::is_switchable`]) is
    /// [`ExtensionError::NotSwitchable`]; no such part in the data folder
    /// [`ExtensionError::Unknown`]. Returns its kind.
    pub fn set_enabled(
        &self,
        db: &Database,
        id: &str,
        enabled: bool,
    ) -> Result<Kind, ExtensionError> {
        let unknown = || ExtensionError::Unknown(id.to_owned());
        let (package, part) = split_part_id(id).ok_or_else(unknown)?;
        let _writing = write_lock();
        let package = self.get(package)?;
        let kind = package.part(part).ok_or_else(unknown)?.kind;
        if !kind.is_switchable() {
            return Err(ExtensionError::NotSwitchable(id.to_owned()));
        }
        db.set_extension_enabled(id, kind, enabled)?;
        Ok(kind)
    }

    /// Approves the plugins of the package `id` or takes the approval back,
    /// keeping it in `db` ([`crate::extension_state`]): the
    /// administrator's confirmation that the code of all its plugins may
    /// run in the browsers of the displays. An approval keeps the plugins
    /// and the rights each asks for ([`crate::extension_state`]), so that a
    /// later version that asks for more needs a new one
    /// ([`upload`](Self::upload)). A plugin runs only while its
    /// package's plugins are approved and it is on. Also a package with a
    /// problem, as far as its manifest can be read. A package without a
    /// plugin is [`ExtensionError::NotSwitchable`]; one not in the data
    /// folder [`ExtensionError::Unknown`]. Returns its plugins' ids.
    pub fn set_plugins_approved(
        &self,
        db: &Database,
        id: &str,
        approved: bool,
    ) -> Result<Vec<String>, ExtensionError> {
        let _writing = write_lock();
        let package = self.get(id)?;
        if !package.has_plugins() {
            return Err(ExtensionError::NotSwitchable(id.to_owned()));
        }
        let path = self.package_folder(id)?;
        let plugins = approved.then(|| {
            manifest_value(&path)
                .map(|value| plugin_rights(&value))
                .unwrap_or_default()
        });
        db.set_plugins_approved(id, plugins.as_ref())?;
        Ok(package
            .parts_of(Kind::Plugin)
            .map(|part| part_id(id, &part.id))
            .collect())
    }
}
