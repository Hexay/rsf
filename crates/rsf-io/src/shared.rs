//! Small vanilla helpers outside IOEntity that the census files under electricity (the IO
//! classes are their only server callers): pure over the values the host passes in, engine
//! calls through [`Env`].

use crate::env::Env;

/// port: TriggerBase.get_HasAnyContents — `contents` neither null nor empty.
pub fn trigger_has_any_contents(contents: Option<usize>) -> bool {
    contents.is_some_and(|n| n > 0)
}

/// port: UnityEngine.GameObjectEx.IsOnLayer(UnityEngine.GameObject,System.Int32) — `go.layer == layer`, false for no object.
pub fn is_on_layer(go_layer: Option<i32>, layer: i32) -> bool {
    go_layer == Some(layer)
}

/// `OBB(position, size, rotation)`'s arguments.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ObbArgs {
    pub position: [f32; 3],
    pub size: [f32; 3],
    pub rotation: [f32; 4],
}

/// port: BoatBuildingStation.GetBuildAreaOBB — the area's transform, `lossyScale` padded on
/// every side.
pub fn build_area_obb(position: [f32; 3], lossy_scale: [f32; 3], rotation: [f32; 4], padding: f32) -> ObbArgs {
    let p = padding * 2.0;
    ObbArgs { position, size: lossy_scale.map(|s| s + p), rotation }
}

/// port: BaseEntity.GetNearestBuildingPrivilege(System.Boolean,System.Single,System.Boolean) —`GetBuildingPrivilege(WorldSpaceBounds(), cached,
/// cacheDuration, null, ignorePosition)`.
pub fn nearest_building_privilege(env: &mut dyn Env, id: u64, cached: bool, cache_duration: f32, ignore_position: bool) -> Option<u64> {
    env.building_privilege_in_bounds(id, cached, cache_duration, ignore_position)
}

/// port: BaseMountable.EyeCenterForPlayer — `eyeCenterOverride`'s position for the mounted
/// player, else zero.
pub fn eye_center_for_player(mounted_here: bool, eye_center_override: [f32; 3]) -> [f32; 3] {
    if mounted_here { eye_center_override } else { [0.0; 3] }
}

/// port: CompanionServer.Server.get_IsEnabled — `App.port >= 0`, a server id, a listener.
pub fn companion_is_enabled(app_port: i32, server_id: &str, has_listener: bool) -> bool {
    app_port >= 0 && !server_id.trim().is_empty() && has_listener
}

/// port: NexusServer.get_NexusId — `ZoneClient?.Zone?.NexusId`.
pub fn nexus_id(zone_nexus_id: Option<Option<i32>>) -> Option<i32> {
    zone_nexus_id.flatten()
}

/// port: CompanionServer.NotificationList.ToList — the subscriptions in the set's order.
pub fn notification_list(subscriptions: &[u64]) -> Vec<u64> {
    subscriptions.to_vec()
}

/// port: FileStorage.Remove — the `(crc, type, entity)` row and the crc's cache entry.
pub fn file_storage_remove(env: &mut dyn Env, crc: u32, ty: i32, entity: u64) {
    env.file_storage_remove(crc, ty, entity);
}

/// `BoomBox.ServerValidStations` with `lastParsedServerList`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Stations {
    /// Name → url, in insertion order (a Dictionary without removals).
    pub valid: Vec<(String, String)>,
    pub last_parsed: Option<String>,
}

/// port: BoomBox.ParseServerUrlList — `name,url,name,url,…`; an odd count leaves the list empty
/// and unparsed, a repeated name is skipped.
pub fn parse_server_url_list(s: &mut Stations, server_url_list: &str) {
    if s.last_parsed.as_deref() == Some(server_url_list) {
        return;
    }
    s.valid.clear();
    if !server_url_list.is_empty() {
        let a: Vec<&str> = server_url_list.split(',').collect();
        if !a.len().is_multiple_of(2) {
            return;
        }
        for p in a.chunks(2) {
            if !s.valid.iter().any(|(k, _)| k == p[0]) {
                s.valid.push((p[0].to_owned(), p[1].to_owned()));
            }
        }
    }
    s.last_parsed = Some(server_url_list.to_owned());
}

/// `StringExtensions.Truncate(str, max)` (no appendage): the first `max` UTF-16 units. A cut inside
/// a surrogate pair leaves .NET a lone high surrogate, which its UTF-8 encoder writes as U+FFFD.
fn truncate(s: &str, max: usize) -> String {
    let mut out = String::new();
    let mut n = 0;
    for c in s.chars() {
        n += c.len_utf16();
        if n > max {
            if n == max + 1 && c.len_utf16() == 2 {
                out.push('\u{FFFD}');
            }
            break;
        }
        out.push(c);
    }
    out
}

/// The values TryGetServerPairingData reads.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Pairing<'a> {
    pub public_ip: Option<&'a str>,
    pub server_id: &'a str,
    pub hostname: &'a str,
    pub description: &'a str,
    pub header_image: &'a str,
    pub logo_image: &'a str,
    pub url: &'a str,
    pub app_port: i32,
    /// `NexusServer.Started`, `NexusId`, `ZoneKey`, `Nexus.endpoint`.
    pub nexus: Option<(Option<i32>, Option<&'a str>, &'a str)>,
}

/// port: CompanionServer.Util.TryGetServerPairingData — `None` without a public IP or server id.
pub fn server_pairing_data(p: &Pairing) -> Option<Vec<(&'static str, String)>> {
    let ip = p.public_ip.unwrap_or("");
    if ip.trim().is_empty() || p.server_id.trim().is_empty() {
        return None;
    }
    let mut d = vec![
        ("id", p.server_id.to_owned()),
        ("name", truncate(p.hostname, 128)),
        ("desc", truncate(p.description, 512)),
        ("img", truncate(p.header_image, 128)),
        ("logo", truncate(p.logo_image, 128)),
        ("url", truncate(p.url, 128)),
        ("ip", ip.to_owned()),
        ("port", p.app_port.to_string()),
    ];
    if let Some((Some(id), Some(zone), endpoint)) = p.nexus {
        d.extend([("nexus", endpoint.to_owned()), ("nexusId", id.to_string()), ("nexusZone", zone.to_owned())]);
    }
    Some(d)
}

/// port: PlayerEyes.get_center — a mount's eye centre when it gives one, else the eye height
/// between standing (0.9) and ducked (0.55) along the player's up.
pub fn eyes_center(mounted_center: Option<[f32; 3]>, position: [f32; 3], up: [f32; 3], ducking: f32) -> [f32; 3] {
    // Unity's Vector3 != is approximate: squared length of the difference ≥ 1e-10
    if let Some(v) = mounted_center.filter(|v| v[0] * v[0] + v[1] * v[1] + v[2] * v[2] >= 9.999_999_4e-11) {
        return v;
    }
    let h = crate::wheel::lerp(0.9, 0.55, ducking);
    [position[0] + up[0] * h, position[1] + up[1] * h, position[2] + up[2] * h]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn station_list() {
        let mut s = Stations::default();
        parse_server_url_list(&mut s, "a,http://x,b,http://y,a,http://z");
        assert_eq!(s.valid, vec![("a".into(), "http://x".into()), ("b".into(), "http://y".into())]);
        parse_server_url_list(&mut s, "a,b,c");
        assert!(s.valid.is_empty());
        assert_eq!(s.last_parsed.as_deref(), Some("a,http://x,b,http://y,a,http://z"));
    }

    #[test]
    fn truncate_counts_utf16_units() {
        assert_eq!(truncate("abc", 5), "abc");
        assert_eq!(truncate("ab\u{1F600}c", 4), "ab\u{1F600}");
        assert_eq!(truncate("ab\u{1F600}c", 3), "ab\u{FFFD}");
        assert_eq!(truncate("ab\u{1F600}c", 2), "ab");
    }
}
