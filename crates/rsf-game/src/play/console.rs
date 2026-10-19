//! ` opens a console line: Enter sends it as a client console command (`global.teleportpos
//! x,y,z`, `inventory.endloot`, ...), Esc or ` cancels. While open the keyboard is the line's.

use super::act::Act;
use crate::player::input::Focus;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::picking::Pickable;
use bevy::prelude::*;
use bevy::ui::px;
use rsf_client::Action;

#[derive(Component)]
pub struct ConsoleLine;

#[derive(Default)]
pub struct Line(String);

pub fn spawn_console(mut commands: Commands) {
    commands.spawn((
        ConsoleLine,
        Text::new(""),
        TextFont::from_font_size(15.0),
        TextColor(Color::WHITE),
        BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.6)),
        Node {
            position_type: PositionType::Absolute,
            bottom: px(80),
            left: px(6),
            padding: UiRect::all(px(4)),
            display: Display::None,
            ..default()
        },
        Pickable::IGNORE,
    ));
}

pub fn run_console(
    mut keys: MessageReader<KeyboardInput>,
    mut focus: ResMut<Focus>,
    mut line: Local<Line>,
    act: Act,
    mut ui: Query<(&mut Text, &mut Node), With<ConsoleLine>>,
) {
    let was = focus.typing;
    for k in keys.read().filter(|k| k.state.is_pressed()) {
        if !focus.typing {
            focus.typing = k.key_code == KeyCode::Backquote;
            continue;
        }
        match &k.logical_key {
            Key::Enter => {
                let cmd = std::mem::take(&mut line.0);
                if !cmd.trim().is_empty() {
                    info!("console: {cmd}");
                    act.send(Action::Console(cmd));
                }
                focus.typing = false;
            }
            Key::Escape => focus.typing = false,
            _ if k.key_code == KeyCode::Backquote => focus.typing = false,
            Key::Backspace => {
                line.0.pop();
            }
            Key::Character(s) => line.0.push_str(s),
            Key::Space => line.0.push(' '),
            _ => {}
        }
    }
    if !focus.typing && was {
        line.0.clear();
    }
    if let Ok((mut text, mut node)) = ui.single_mut() {
        let display = if focus.typing {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
        let shown = format!("> {}_", line.0);
        if focus.typing && **text != shown {
            **text = shown;
        }
    }
}
