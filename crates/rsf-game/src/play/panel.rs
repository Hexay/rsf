//! Tab: the inventory panel (main, belt, wear) plus the open loot container's slots. It opens
//! by itself when the server starts a loot session; closing it ends that session. Drag a slot
//! onto another to move the stack (MoveItem), onto the backdrop to drop it (ItemCmd "drop").

use super::act::Act;
use super::slot::{Slot, spawn_grid};
use crate::player::input::Focus;
use bevy::picking::Pickable;
use bevy::picking::events::PointerDragDrop;
use bevy::prelude::*;
use bevy::ui::{percent, px};
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};
use rsf_client::inventory::{BELT, MAIN};
use rsf_client::{Action, PlayerState};

/// `PlayerInventory.Type.Wear`.
const WEAR: usize = 2;

#[derive(Component)]
pub struct PanelRoot;

/// Everything around the window: a drop here drops the item.
#[derive(Component)]
pub struct Backdrop;

/// Tab toggles; Esc closes; a new loot session opens it.
pub fn toggle_panel(
    keys: Res<ButtonInput<KeyCode>>,
    act: Act,
    mut focus: ResMut<Focus>,
    mut cursor: Query<&mut CursorOptions, With<PrimaryWindow>>,
    mut loot_seen: Local<u64>,
) {
    if focus.typing {
        return;
    }
    let loot = act.feed.state.loot.entity;
    let opened_loot = loot != 0 && loot != *loot_seen;
    *loot_seen = loot;
    let want = if opened_loot {
        true
    } else if keys.just_pressed(KeyCode::Tab) {
        !focus.panel
    } else if keys.just_pressed(KeyCode::Escape) {
        false
    } else {
        focus.panel
    };
    if want == focus.panel {
        return;
    }
    focus.panel = want;
    if !want && loot != 0 {
        act.send(Action::EndLoot);
    }
    if let Ok(mut c) = cursor.single_mut() {
        c.grab_mode = if want {
            CursorGrabMode::None
        } else {
            CursorGrabMode::Locked
        };
        c.visible = want;
    }
}

/// Rebuilds the panel when it opens or closes and whenever the inventory or loot changes.
pub fn update_panel(
    mut commands: Commands,
    act: Act,
    focus: Res<Focus>,
    root: Query<Entity, With<PanelRoot>>,
    mut last: Local<Option<(PlayerState, u64, bool)>>,
) {
    let key = (
        act.feed.state.clone(),
        act.hand.active,
        act.items.defs.is_some(),
    );
    let open = root.single().ok();
    if !focus.panel {
        if let Some(r) = open {
            commands.entity(r).despawn();
        }
        *last = None;
        return;
    }
    if open.is_some() && last.as_ref() == Some(&key) {
        return;
    }
    if let Some(r) = open {
        commands.entity(r).despawn();
    }
    *last = Some(key);
    let state = &act.feed.state;
    commands
        .spawn((
            PanelRoot,
            Backdrop,
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                column_gap: px(24),
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.35)),
            GlobalZIndex(10),
        ))
        .with_children(|p| {
            window(p, |w| {
                for (title, ty, cols) in [("Inventory", MAIN, 6), ("Belt", BELT, 6), ("Wear", WEAR, 7)] {
                    if let Some(c) = &state.inventory.containers[ty] {
                        heading(w, title);
                        spawn_grid(w, &act.items, c, cols, act.hand.active, true);
                    }
                }
            });
            if state.loot.entity != 0 {
                window(p, |w| {
                    heading(w, &format!("Loot: {}", state.loot.panel));
                    for c in &state.loot.containers {
                        spawn_grid(w, &act.items, c, 6, 0, true);
                    }
                });
            }
        });
}

/// A window column; it swallows drops that miss a slot, so only the backdrop drops items.
fn window(p: &mut ChildSpawnerCommands, body: impl FnOnce(&mut ChildSpawnerCommands)) {
    p.spawn((
        Node {
            flex_direction: FlexDirection::Column,
            padding: UiRect::all(px(10)),
            row_gap: px(6),
            ..default()
        },
        BackgroundColor(Color::srgba(0.05, 0.05, 0.05, 0.9)),
    ))
    .with_children(body);
}

fn heading(p: &mut ChildSpawnerCommands, title: &str) {
    p.spawn((
        Text::new(title),
        TextFont::from_font_size(14.0),
        TextColor(Color::srgb(0.85, 0.85, 0.85)),
        Pickable::IGNORE,
    ));
}

pub fn handle_drops(
    mut drops: MessageReader<PointerDragDrop>,
    slots: Query<&Slot>,
    backdrop: Query<(), With<Backdrop>>,
    act: Act,
) {
    for d in drops.read() {
        let Some((item, amount)) = slots.get(d.dropped).ok().and_then(|s| s.item) else {
            continue;
        };
        if let Ok(to) = slots.get(d.entity) {
            if to.item.map(|i| i.0) == Some(item) {
                continue;
            }
            act.send(Action::MoveItem {
                item,
                container: to.container,
                slot: to.index as i8,
                amount: amount.max(0) as u32,
            });
        } else if backdrop.contains(d.entity) && act.feed.state.inventory.find(item).is_some() {
            act.send(Action::Drop { item, amount });
        }
    }
}
