//! Test mod for the host runtime and the bridge spike. The player names `boom` and `spin`
//! deliberately trap and overrun the hook budget, so containment can be checked end to end.

wit_bindgen::generate!({ world: "rsf-mod", path: "../../wit" });

use rsf::mods::server;
use rsf::mods::types::Vec3;

const WELCOME_BOX: &str = "assets/prefabs/deployable/woodenbox/woodbox_deployed.prefab";

struct Hello;

impl Guest for Hello {
    fn hooks() -> Vec<Hook> {
        vec![Hook::PlayerConnected, Hook::EntitySpawned, Hook::EntityTakeDamage]
    }

    /// Closes the loop for the spawn command queued in `on_player_connected`.
    fn on_entity_spawned(entity: Entity) {
        if entity.prefab == WELCOME_BOX {
            server::log(&format!("hello: box {} spawned at ({:.1}, {:.1}, {:.1})", entity.id, entity.pos.x, entity.pos.y, entity.pos.z));
        }
    }

    fn on_player_connected(player: Player) {
        match player.name.as_str() {
            "boom" => panic!("hello: deliberate trap"),
            "spin" => loop {
                std::hint::black_box(());
            },
            _ => {}
        }
        server::chat_to(player.steam_id, &format!("welcome, {}", player.name));
        server::spawn_entity(WELCOME_BOX, Vec3 { x: 1.0, y: 2.0, z: 3.0 });
    }

    /// Environmental damage (no attacker) is cancelled; player damage is halved.
    fn on_entity_take_damage(damage: Damage) -> DamageResult {
        match damage.attacker {
            None => DamageResult::Cancel,
            Some(_) => DamageResult::Scale(0.5),
        }
    }
}

export!(Hello);
