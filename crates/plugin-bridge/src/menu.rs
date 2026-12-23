//! The plugin menu model: one source of truth for both the
//! application's "Plugins" menu and the synthesized `HMENU` a plugin
//! can query and extend.
//!
//! The model is built from the `FuncItem` arrays the loader read at
//! load time (and can re-read when a plugin changes an item caption in
//! place). It is pure data — the Windows layer projects it into real
//! menus, and the application renders it in its own menu; because both
//! read the same model they cannot disagree.
//!
//! Command-id rule (mirroring the reference's flat table): each
//! callable `FuncItem`, in array order across all plugins, receives
//! `ID_PLUGINS_CMD + running_index`; separator entries consume no id.
//! The ids are assigned once at load and stay stable for the session.

use crate::abi::ShortcutKey;
use crate::abi::consts::ID_PLUGINS_CMD;

/// One plugin command, mirroring the portable part of a `FuncItem`.
///
/// The plugin's function pointer is intentionally absent: it is
/// Windows-owned state kept in the loader's command table, keyed by
/// the same `cmd_id`. This keeps the model portable and pointer-free.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FuncItemMirror {
    /// The menu caption (copied from the plugin's buffer).
    pub name: String,
    /// The host-assigned command id (`ID_PLUGINS_CMD + index`).
    pub cmd_id: u32,
    /// True when the plugin's entry has no function (a separator).
    pub separator: bool,
    /// True when the menu item starts checked (`_init2Check`).
    pub init_checked: bool,
    /// The default shortcut the plugin requested, if any.
    pub shortcut: Option<ShortcutKey>,
}

impl FuncItemMirror {
    /// Builds a callable entry with its assigned id.
    pub fn command(
        name: String,
        cmd_id: u32,
        init_checked: bool,
        shortcut: Option<ShortcutKey>,
    ) -> Self {
        FuncItemMirror {
            name,
            cmd_id,
            separator: false,
            init_checked,
            shortcut,
        }
    }

    /// Builds a separator entry (no id is consumed for these).
    pub fn separator() -> Self {
        FuncItemMirror {
            name: String::new(),
            cmd_id: 0,
            separator: true,
            init_checked: false,
            shortcut: None,
        }
    }
}

/// One plugin's submenu: the plugin display name and its items.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginMenu {
    /// The plugin name as returned by `getName` (the submenu caption).
    pub name: String,
    /// The plugin's items in `FuncItem` array order.
    pub items: Vec<FuncItemMirror>,
}

impl PluginMenu {
    /// Builds the submenu for a plugin.
    pub fn new(name: String, items: Vec<FuncItemMirror>) -> Self {
        PluginMenu { name, items }
    }
}

/// The whole "Plugins" menu.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Model {
    plugins: Vec<PluginMenu>,
}

impl Model {
    /// Creates a model from already-assigned plugin submenus.
    pub fn new(plugins: Vec<PluginMenu>) -> Self {
        Model { plugins }
    }

    /// The plugin submenus, in menu order.
    pub fn plugins(&self) -> &[PluginMenu] {
        &self.plugins
    }

    /// Looks a command id up across all plugins; returns the caption.
    pub fn caption_for(&self, cmd_id: u32) -> Option<&str> {
        self.item_for(cmd_id).map(|item| item.name.as_str())
    }

    /// Finds the item with the given command id.
    pub fn item_for(&self, cmd_id: u32) -> Option<&FuncItemMirror> {
        self.plugins
            .iter()
            .flat_map(|p| p.items.iter())
            .find(|item| !item.separator && item.cmd_id == cmd_id)
    }

    /// Sets the checked state for a command id
    /// (`NPPM_SETMENUITEMCHECK` target). Returns false when the id is
    /// unknown.
    pub fn set_checked(&mut self, cmd_id: u32, checked: bool) -> bool {
        let Some(item) = self
            .plugins
            .iter_mut()
            .flat_map(|p| p.items.iter_mut())
            .find(|item| !item.separator && item.cmd_id == cmd_id)
        else {
            return false;
        };
        item.init_checked = checked;
        true
    }

    /// The checked state for a command id, if the id is known.
    pub fn checked(&self, cmd_id: u32) -> Option<bool> {
        self.item_for(cmd_id).map(|item| item.init_checked)
    }

    /// Iterates every assigned command id in order.
    pub fn command_ids(&self) -> impl Iterator<Item = u32> + '_ {
        self.plugins
            .iter()
            .flat_map(|p| p.items.iter())
            .filter(|item| !item.separator)
            .map(|item| item.cmd_id)
    }
}

/// Assigns command ids to a plugin's raw items and returns the
/// assigned set, starting from `next_cmd_id` (the running counter the
/// loader owns, initialized to `ID_PLUGINS_CMD`).
///
/// Separator entries keep `cmd_id == 0` and do not advance the
/// counter, matching the reference's flat `_pluginsCommands` table.
pub fn assign_ids(items: &mut [FuncItemMirror], next_cmd_id: &mut u32) {
    for item in items.iter_mut() {
        if item.separator {
            continue;
        }
        item.cmd_id = *next_cmd_id;
        *next_cmd_id = next_cmd_id.saturating_add(1);
    }
}

/// The initial running command-id counter.
pub const FIRST_CMD_ID: u32 = ID_PLUGINS_CMD;

#[cfg(test)]
mod tests {
    use super::*;

    fn shortcut(ctrl: bool, key: u8) -> ShortcutKey {
        ShortcutKey {
            is_ctrl: ctrl as u8,
            is_alt: 0,
            is_shift: 0,
            key,
        }
    }

    #[test]
    fn ids_are_assigned_to_callable_items_only() {
        let mut items = vec![
            FuncItemMirror::command("About".into(), 0, false, None),
            FuncItemMirror::separator(),
            FuncItemMirror::command("Convert".into(), 0, true, Some(shortcut(true, b'K'))),
        ];
        let mut next = FIRST_CMD_ID;
        assign_ids(&mut items, &mut next);
        assert_eq!(items[0].cmd_id, 22000);
        assert_eq!(items[1].cmd_id, 0);
        assert_eq!(items[2].cmd_id, 22001);
        assert_eq!(next, 22002);
    }

    #[test]
    fn ids_continue_across_plugins() {
        let mut first = vec![FuncItemMirror::command("A".into(), 0, false, None)];
        let mut second = vec![
            FuncItemMirror::command("B".into(), 0, false, None),
            FuncItemMirror::separator(),
            FuncItemMirror::command("C".into(), 0, false, None),
        ];
        let mut next = FIRST_CMD_ID;
        assign_ids(&mut first, &mut next);
        assign_ids(&mut second, &mut next);
        assert_eq!(first[0].cmd_id, 22000);
        assert_eq!(second[0].cmd_id, 22001);
        assert_eq!(second[2].cmd_id, 22002);
    }

    #[test]
    fn model_lookup_and_check_state() {
        let mut items = vec![
            FuncItemMirror::command("Toggle".into(), 22000, true, None),
            FuncItemMirror::command("Run".into(), 22001, false, None),
        ];
        let mut next = FIRST_CMD_ID;
        assign_ids(&mut items, &mut next);
        let mut model = Model::new(vec![PluginMenu::new("Demo".into(), items)]);

        assert_eq!(model.caption_for(22001), Some("Run"));
        assert_eq!(model.caption_for(22002), None);
        assert_eq!(model.checked(22000), Some(true));

        assert!(model.set_checked(22000, false));
        assert_eq!(model.checked(22000), Some(false));
        assert!(!model.set_checked(4242, true));
    }

    #[test]
    fn command_ids_iterates_in_order() {
        let mut items = vec![
            FuncItemMirror::command("A".into(), 0, false, None),
            FuncItemMirror::separator(),
            FuncItemMirror::command("B".into(), 0, false, None),
        ];
        let mut next = FIRST_CMD_ID;
        assign_ids(&mut items, &mut next);
        let model = Model::new(vec![PluginMenu::new("P".into(), items)]);
        assert_eq!(model.command_ids().collect::<Vec<_>>(), [22000, 22001]);
    }
}
