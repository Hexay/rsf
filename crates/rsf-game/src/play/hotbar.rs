//! Always on screen in first person: the belt (the held slot highlighted), a crosshair, and
//! what the crosshair is on with the E action it offers.

use super::act::Act;
use super::slot::spawn_grid;
use bevy::picking::Pickable;
use bevy::prelude::*;
use bevy::ui::{percent, px};
use rsf_client::inventory::BELT;
use rsf_proto::generated::protobuf::ItemContainer;

#[derive(Component)]
pub struct HotbarRoot;

#[derive(Component)]
pub struct TargetLabel;

pub fn spawn_hotbar(mut commands: Commands) {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|c| {
            c.spawn((
                Text::new("+"),
                TextFont::from_font_size(18.0),
                TextColor(Color::srgba(1.0, 1.0, 1.0, 0.8)),
                Pickable::IGNORE,
            ));
            c.spawn((
                TargetLabel,
                Text::new(""),
                TextFont::from_font_size(14.0),
                TextColor(Color::WHITE),
                Node {
                    position_type: PositionType::Absolute,
                    top: percent(54),
                    ..default()
                },
                Pickable::IGNORE,
            ));
        });
    commands.spawn((
        HotbarRoot,
        Node {
            position_type: PositionType::Absolute,
            bottom: px(12),
            width: percent(100),
            justify_content: JustifyContent::Center,
            ..default()
        },
        Pickable::IGNORE,
    ));
}

/// Rebuilds the belt when its contents, the held item or the item names change.
pub fn update_hotbar(
    mut commands: Commands,
    act: Act,
    root: Query<Entity, With<HotbarRoot>>,
    mut last: Local<Option<(Option<ItemContainer>, u64, bool)>>,
) {
    let Ok(root) = root.single() else { return };
    let belt = act.feed.state.inventory.containers[BELT].as_ref();
    let key = (belt.cloned(), act.hand.active, act.items.defs.is_some());
    if last.as_ref() == Some(&key) {
        return;
    }
    *last = Some(key);
    commands.entity(root).despawn_children();
    if let Some(belt) = belt {
        commands.entity(root).with_children(|p| {
            spawn_grid(p, &act.items, belt, 6, act.hand.active, false);
        });
    }
}

pub fn update_target_label(mut act: Act, mut label: Query<&mut Text, With<TargetLabel>>) {
    let Ok(mut text) = label.single_mut() else {
        return;
    };
    let line = match act.aim.hit.filter(|h| h.entity != 0) {
        None => String::new(),
        Some(h) => {
            let name = act
                .feed
                .cache
                .get(h.entity)
                .and_then(|e| act.db_prefab_name(e.prefab_id))
                .unwrap_or_else(|| format!("entity {}", h.entity));
            match act.use_target() {
                Some((_, u)) => format!("{name}  [E] {}", u.verb()),
                None => format!("{name}  {:.1} m", h.distance),
            }
        }
    };
    if **text != line {
        **text = line;
    }
}
