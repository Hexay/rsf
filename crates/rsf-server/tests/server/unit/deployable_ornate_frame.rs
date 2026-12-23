//! A placed OrnateFrame's `FrameText` is null until set: "" is a change once (`EqualityComparer<string>`).

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{BaseEntity, Entity as ProtoEntity};
use rsf_server::deployable::ctx::Rpc;
use rsf_server::deployable::signs;
use rsf_server::entity::saved::Restored;
use rsf_server::entity::{NetId, Networkable, Transform};
use rsf_server::probe::{V, inventory};
use rsf_server::truth::{PrefabInfo, Prefabs};
use rsf_server::watch::Field;

const FRAME: u32 = 7;
const TEXT: i64 = 1 << 1;
const COLOUR: i64 = 1 << 2;

fn queue() -> &'static Field {
    inventory::iter::<Field>().find(|f| f.path == "_serverSyncVarQueue").unwrap()
}

fn placed() -> (World, Entity) {
    let mut w = World::new();
    let chain = ["OrnateFrame", "PhotoFrame", "BaseEntity"].map(String::from).to_vec();
    w.insert_resource(Prefabs::new([PrefabInfo { id: FRAME, type_name: chain[0].clone(), chain, ..Default::default() }]));
    w.insert_resource(rsf_server::sim::SimTime::default());
    let record = ProtoEntity { base_entity: Some(Box::new(BaseEntity::default())), ..Default::default() };
    let net = Networkable { id: NetId(1), prefab_id: FRAME, group: None, creation_frame: 0 };
    let e = w.spawn((net, Transform::default(), Restored(record))).id();
    signs::server_init(&mut w, e);
    (w, e)
}

/// The vars `RPC_ConfigureFrame(text, black)` queues.
fn configure(w: &mut World, e: Entity, text: &str) -> V {
    (queue().set.unwrap())(w, e, &0.into()).unwrap();
    let mut args = (text.len() as u32).to_le_bytes().to_vec();
    args.extend(text.as_bytes());
    [0f32, 0.0, 0.0, 1.0].iter().for_each(|c| args.extend(c.to_le_bytes()));
    let rpc = Rpc { player: e, target: e, key: "OrnateFrame.RPC_ConfigureFrame", args: &args };
    signs::handler(rpc.key).unwrap()(w, &rpc).ok().unwrap();
    (queue().read)(w, e).unwrap()
}

#[test]
fn an_empty_text_is_sent_once() {
    let (mut w, e) = placed();
    assert_eq!((queue().read)(&w, e), Some(V::Int(COLOUR)));
    assert_eq!(configure(&mut w, e, ""), V::Int(TEXT));
    assert_eq!(configure(&mut w, e, ""), V::Int(0));
    assert_eq!(configure(&mut w, e, "a"), V::Int(TEXT));
    assert_eq!(configure(&mut w, e, ""), V::Int(TEXT));
}
