use std::sync::Arc;

use rsf_server::rcon::hub::Hub;
use rsf_server::rcon::log::*;
use crate::rcon::bans::Bans;
use tracing_subscriber::layer::SubscriberExt;

/// (Message, Identifier, Type) of everything queued; parallel tests' console lines may be among them.
fn drain(rx: &mut tokio::sync::mpsc::Receiver<Arc<str>>) -> Vec<(String, i64, String)> {
    std::iter::from_fn(|| rx.try_recv().ok())
        .map(|j| serde_json::from_str::<serde_json::Value>(&j).unwrap())
        .map(|v| (v["Message"].as_str().unwrap().to_owned(), v["Identifier"].as_i64().unwrap(), v["Type"].as_str().unwrap().to_owned()))
        .collect()
}

#[test]
fn logs_broadcast_and_command_output_goes_to_its_client() {
    let hub = Hub::new(Bans::default());
    register(&hub);
    let (a, mut ra) = hub.add("127.0.0.1".parse().unwrap());
    let (_b, mut rb) = hub.add("127.0.0.1".parse().unwrap());
    let sub = tracing_subscriber::registry().with(Layer);
    tracing::subscriber::with_default(sub, || {
        tracing::warn!(n = 3, "rcon log test");
        replying_to(&hub, a, 9, || tracing::info!("rcon log inside"));
        quiet(|| tracing::info!("rcon log hidden"));
    });
    let (a, b) = (drain(&mut ra), drain(&mut rb));
    let warn = ("rcon log test n=3".to_owned(), 0, "Warning".to_owned());
    assert!(a.contains(&warn) && b.contains(&warn));
    assert!(a.contains(&("rcon log inside".to_owned(), 9, "Generic".to_owned())));
    assert!(!a.iter().chain(&b).any(|m| m.0 == "rcon log hidden"));
    assert!(!b.iter().any(|m| m.0 == "rcon log inside"));
}
