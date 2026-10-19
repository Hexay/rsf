//! An item container drawn as a grid of slots (the hotbar, the inventory and loot panels). Each
//! slot node carries [`Slot`], which the panel's drag and drop reads.

use super::items::Items;
use bevy::picking::Pickable;
use bevy::prelude::*;
use bevy::ui::px;
use rsf_proto::generated::protobuf::ItemContainer;

pub const SLOT_W: f32 = 78.0;
pub const SLOT_H: f32 = 52.0;
const GAP: f32 = 4.0;

#[derive(Component, Clone, Copy, Debug)]
pub struct Slot {
    pub container: u64,
    pub index: i32,
    /// (item uid, amount) in it.
    pub item: Option<(u64, i32)>,
}

fn label(items: &Items, itemid: i32, amount: i32) -> String {
    let name = items.name(itemid);
    if amount > 1 {
        format!("{name}\nx{amount}")
    } else {
        name
    }
}

/// `container`'s slots under `parent`, `cols` per row; the slot holding `active` is
/// highlighted. `pickable` slots take part in drag and drop.
pub fn spawn_grid(
    parent: &mut ChildSpawnerCommands,
    items: &Items,
    container: &ItemContainer,
    cols: u16,
    active: u64,
    pickable: bool,
) {
    let width = f32::from(cols) * (SLOT_W + GAP);
    let pick = if pickable {
        Pickable::default()
    } else {
        Pickable::IGNORE
    };
    parent
        .spawn((
            Node {
                width: px(width),
                flex_wrap: FlexWrap::Wrap,
                column_gap: px(GAP),
                row_gap: px(GAP),
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|grid| {
            for index in 0..container.slots.max(0) {
                let item = container.contents.iter().find(|i| i.slot == index);
                let held = item.is_some_and(|i| active != 0 && i.uid.0 == active);
                grid.spawn((
                    Slot {
                        container: container.uid.0,
                        index,
                        item: item.map(|i| (i.uid.0, i.amount)),
                    },
                    Node {
                        width: px(SLOT_W),
                        height: px(SLOT_H),
                        padding: UiRect::all(px(3)),
                        border: UiRect::all(px(1)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.1, 0.1, 0.1, if held { 0.85 } else { 0.6 })),
                    BorderColor::all(if held {
                        Color::srgb(0.9, 0.75, 0.3)
                    } else {
                        Color::srgba(1.0, 1.0, 1.0, 0.25)
                    }),
                    pick,
                ))
                .with_children(|s| {
                    if let Some(i) = item {
                        s.spawn((
                            Text::new(label(items, i.itemid, i.amount)),
                            TextFont::from_font_size(11.0),
                            TextColor(Color::WHITE),
                            Pickable::IGNORE,
                        ));
                    }
                });
            }
        });
}
