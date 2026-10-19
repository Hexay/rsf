//! Playing on a live join beyond moving: item definitions from the install (`items`), what the
//! crosshair is on (`aim`, `interact`), the actions (`act`) and their bindings (`input`), and
//! the UI: belt + crosshair (`hotbar`), inventory/loot panel (`panel`), console line (`console`).
//! Every action goes to the server through `rsf_client::Action`.

pub mod act;
pub mod aim;
#[cfg(test)]
mod aim_tests;
mod console;
mod hotbar;
mod input;
pub mod interact;
pub mod items;
mod panel;
mod slot;

use crate::net::entities::apply_entity_packets;
use crate::player::{input as player_input, sync};
use bevy::prelude::*;

pub struct PlayPlugin {
    /// Bindings and on-screen UI (off while capturing fidelity frames).
    pub ui: bool,
}

impl Plugin for PlayPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<items::Items>()
            .init_resource::<aim::Aim>()
            .init_resource::<act::Hand>()
            .init_resource::<interact::UseKinds>()
            .add_systems(Startup, items::start_item_load)
            .add_systems(
                Update,
                (
                    items::receive_items,
                    aim::update_aim.after(sync::publish_pose),
                ),
            );
        if !self.ui {
            return;
        }
        app.add_systems(Startup, (hotbar::spawn_hotbar, console::spawn_console))
            .add_systems(
                Update,
                input::read_play_input
                    .after(apply_entity_packets)
                    .before(player_input::toggle_views_and_cursor),
            )
            .add_systems(
                Update,
                (
                    panel::toggle_panel,
                    console::run_console,
                    panel::update_panel,
                    panel::handle_drops,
                    hotbar::update_hotbar,
                    hotbar::update_target_label,
                )
                    .chain()
                    .after(player_input::toggle_views_and_cursor)
                    .after(aim::update_aim),
            );
    }
}
