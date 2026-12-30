//! `BaseSculpture`'s admin commands, with the crcs vanilla printed in accept-pictures-v1.

use rsf_deploy::file_storage::{Kind, crc};
use rsf_deploy::sculpt_shapes::{Draws, populate_with_random_shapes};
use rsf_net::{ConsoleCommandC2S, Packet, Payload};

use super::building_harness::Builder;
use super::harness::{Harness, STEAM, packets, steam_clients};
use super::sculpture_carved::{ICE, announced, block, carve, carved, content, placed};
use super::signs_carried::{SIGN, at_spawn};
use crate::rand::UnityRandom;

const STONE: [u16; 3] = [30, 36, 30];
/// The stone's net id in the recording, and the generator before the frame of its `applyrandomshapes`.
const ID: u64 = 29309;
const STATE: [u32; 4] = [2715920221, 2546041164, 469310714, 2526736459];
/// Where the next recorded draw found the generator.
const AFTER: [u32; 4] = [3577284879, 763090940, 3120923568, 701663962];

struct Unity(UnityRandom);

impl Draws for Unity {
    fn value(&mut self) -> f32 {
        self.0.value()
    }
    fn range(&mut self, min: f32, max: f32) -> f32 {
        self.0.range(min, max)
    }
    fn range_int(&mut self, min: i32, max: i32) -> i32 {
        self.0.range_int(min, max)
    }
    fn rotation_uniform(&mut self) -> [f32; 4] {
        self.0.rotation_uniform()
    }
}

/// The scene's `low` carving: the second block its script sends.
fn low() -> Vec<u8> {
    let script = include_str!("../../../../../data/repro/accept-pictures-1.txt");
    let hex = script.lines().filter_map(|l| l.split_once("SV_SendSculptureUpdate bytes:")).nth(1).unwrap().1;
    let bytes: Vec<u8> = (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap()).collect();
    rsf_deploy::lz4net::decode(&bytes, 81_920)
        .and_then(|b| rsf_net::NetReader::new(&b).proto::<rsf_proto::generated::protobuf::Sculpt>(rsf_proto::Limits::rpc()).ok())
        .and_then(|s| s.data)
        .unwrap()
}

#[test]
fn random_shapes_are_vanillas() {
    assert_eq!(crc(&block(STONE, &low(), ID), Kind::Sculpt), 1261523375, "the block before");
    let (mut cells, mut rng) = (low(), Unity(UnityRandom::from_state(STATE)));
    populate_with_random_shapes(&mut cells, STONE.map(usize::from), &mut rng);
    assert_eq!(crc(&block(STONE, &cells, ID), Kind::Sculpt), 3209116392);
    // Its 89 draws, then 4 of methods the recording has no records of.
    (0..4).for_each(|_| _ = rng.0.next_u32());
    assert_eq!(rng.0.s, AFTER);
}

/// The fixture's sign has no collider of its own: the commands find a sculpture by it.
fn solid() -> crate::sim::Content {
    use rsf_physics::library::{ColliderLibrary, Part, PartShape};
    use rsf_physics::{layers::layer, v3};
    let mut library = ColliderLibrary::default();
    let shape = PartShape::Box { center: v3(0.0, 1.0, 0.0), size: v3(1.0, 2.0, 1.0) };
    library.insert_prefab(SIGN, vec![Part { layer: layer::DEPLOYED, exclude_layers: 0, chain: Vec::new(), shape }]);
    let mut c = content();
    let physics = c.physics.take().unwrap_or_else(crate::physics::Physics::empty);
    c.physics = Some(crate::physics::Physics { library: std::sync::Arc::new(library), ..physics });
    c
}

fn run(b: &mut Builder, line: &str) -> (Vec<String>, Vec<Packet>) {
    let mut out = b.h.send(1, ConsoleCommandC2S(line.into()).encode().unwrap());
    out.extend(b.h.advance(std::time::Duration::from_millis(200)));
    let sent = packets(&out, 1);
    let replies = sent.iter().filter_map(|p| if let Packet::ConsoleMessage(m) = p { Some(m.0.clone()) } else { None }).collect();
    (replies, sent)
}

#[test]
fn an_admin_saves_loads_and_shuffles_a_sculpture() {
    let dir = std::env::temp_dir().join(format!("rsf-sculpture-cmd-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let config = |c: &mut crate::config::ServerConfig| {
        at_spawn(c);
        c.server_folder = Some(dir.clone());
        c.startup = vec![format!("moderatorid {}", STEAM + 7)];
    };
    steam_clients();
    let mut b = Builder::new(Harness::with_content(config, solid()));
    let admin = crate::console::Source::Client(crate::net::ConnId(1)).is_admin(b.h.sim.world());
    assert!(admin, "the caller is an admin");
    let (e, _) = placed(&mut b);
    carve(&mut b, e, &carved());
    let kept = crc(&block(ICE, &carved(), e), Kind::Sculpt);
    let table = format!("netID {:<11}{:<11}matches \n{e:<6}{kept:<11}{kept:<11}True    \n", "crc", "__sync_crc");
    assert_eq!(run(&mut b, "basesculpture.printcrc 5").0, [table]);
    assert!(run(&mut b, "basesculpture.listsavedsculptures").0.is_empty(), "no folder yet");

    let path = dir.join("sculptures/one.sculpt");
    let player = b.player();
    let look = |b: &mut Builder, y: f32, w: f32| crate::entity::player_eyes::set_body_rotation(b.h.sim.world_mut(), player, rsf_physics::quat(0.0, y, 0.0, w));
    look(&mut b, -std::f32::consts::FRAC_1_SQRT_2, std::f32::consts::FRAC_1_SQRT_2);
    assert!(run(&mut b, "basesculpture.savesculpture one").0.is_empty(), "looks away");
    look(&mut b, std::f32::consts::FRAC_1_SQRT_2, std::f32::consts::FRAC_1_SQRT_2);
    assert_eq!(run(&mut b, "basesculpture.savesculpture one").0, [format!("[SCULPTING] Saved to {}", path.display())]);
    assert_eq!(std::fs::read(&path).unwrap(), block(ICE, &carved(), e));
    assert_eq!(run(&mut b, "basesculpture.listsavedsculptures").0, ["Sculptures \none.sculpt \n"]);

    let (reply, sent) = run(&mut b, "basesculpture.applyrandomshapes 5");
    assert_eq!(reply, ["Applied random shapes to 1 sculptures"]);
    assert!(announced(&sent, e).iter().all(|&c| c != kept) && announced(&sent, e).len() == 1);
    let (reply, sent) = run(&mut b, "basesculpture.loadsculpture one 5");
    assert_eq!(reply, ["Sent data to 1 sculptures"]);
    assert_eq!(announced(&sent, e), [kept]);
    assert!(run(&mut b, "basesculpture.loadsculpture other 5").0.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}
