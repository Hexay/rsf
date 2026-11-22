//! Mission providers (`NPCMissionProvider`, `NPCSimpleMissionProvider`), `MissionManifest`
//! lookups and `ConversationData.FindAllMissionAssignments`. Breadth pass: unwired. Missions are
//! ids (`BaseMission.id`).

use rsf_physics::Vec3;

/// A provider's `ProviderID`, `ProviderPosition` and cached `GetAllMissions`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MissionProvider {
    pub net_id: u64,
    pub position: Vec3,
    cached_all_missions: Option<Vec<u32>>,
}

/// port: NPCMissionProvider.ProviderID
/// port: NPCSimpleMissionProvider.ProviderID
#[crate::probe::hit]
pub fn provider_id(p: &MissionProvider) -> u64 {
    p.net_id
}

/// port: NPCMissionProvider.ProviderPosition
/// port: NPCSimpleMissionProvider.ProviderPosition
#[crate::probe::hit]
pub fn provider_position(p: &MissionProvider) -> Vec3 {
    p.position
}

/// port: NPCMissionProvider.GetAllMissions — conversations' assignments, then the fallbacks; built once.
#[crate::probe::hit]
pub fn npc_get_all_missions<'a>(p: &'a mut MissionProvider, conversations: &[Vec<SpeechNode>], fallback: &[u32]) -> &'a [u32] {
    p.cached_all_missions.get_or_insert_with(|| {
        let mut all = Vec::new();
        for c in conversations {
            find_all_mission_assignments(c, &mut all);
        }
        all.extend_from_slice(fallback);
        all
    })
}

/// port: NPCSimpleMissionProvider.GetAllMissions — a copy of `availableMissions`, built once.
#[crate::probe::hit]
pub fn simple_get_all_missions<'a>(p: &'a mut MissionProvider, available: &[u32]) -> &'a [u32] {
    p.cached_all_missions.get_or_insert_with(|| available.to_vec())
}

/// What a provider's `ServerInit` (after base) does.
#[derive(Debug, Clone, PartialEq)]
pub struct ProviderInit {
    /// `MapMarkerMissionProvider` at the provider, assigned these missions.
    pub marker_missions: Option<Vec<u32>>,
}

/// port: NPCMissionProvider.ServerInit — a marker when it has a valid marker prefab and missions;
/// then `serverMissionProviders.TryAdd(this)` (the caller's).
/// port: NPCSimpleMissionProvider.ServerInit
#[crate::probe::hit]
pub fn provider_server_init(marker_valid: bool, all_missions: &[u32]) -> ProviderInit {
    ProviderInit { marker_missions: (marker_valid && !all_missions.is_empty()).then(|| all_missions.to_vec()) }
}

/// A `ConversationData` speech node as `FindAllMissionAssignments` reads it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SpeechNode {
    /// `MissionListSpeechNodeData` / `SellAnimalsSpeechNodeData`: skipped.
    pub skipped_kind: bool,
    /// Each response's `actionMission` when its action is `AssignMission`.
    pub assign_missions: Vec<Option<u32>>,
}

/// port: ConversationData.FindAllMissionAssignments
#[crate::probe::hit]
pub fn find_all_mission_assignments(nodes: &[SpeechNode], results: &mut Vec<u32>) {
    for n in nodes.iter().filter(|n| !n.skipped_kind) {
        results.extend(n.assign_missions.iter().flatten().copied());
    }
}

/// `MissionManifest`: `missionList` as each entry's mission id (`None`: not a `BaseMission`).
#[derive(Debug, Clone, Default)]
pub struct MissionManifest {
    pub mission_list: Option<Vec<Option<(u32, String)>>>,
    id_cache: std::collections::HashMap<u32, usize>,
}

/// port: MissionManifest.Get — the loaded manifest (`WorldPositionGenerator.PrecalculatePositions` on first load is the world's).
#[crate::probe::hit]
pub fn manifest_get(m: &MissionManifest) -> &MissionManifest {
    m
}

/// port: MissionManifest.GetFromID — the list index of the mission with that id; first hit cached.
#[crate::probe::hit]
pub fn get_from_id(m: &mut MissionManifest, id: u32) -> Option<usize> {
    let list = m.mission_list.as_ref()?;
    if let Some(&i) = m.id_cache.get(&id) {
        return Some(i);
    }
    let i = list.iter().position(|e| e.as_ref().is_some_and(|(mid, _)| *mid == id))?;
    m.id_cache.insert(id, i);
    Some(i)
}

/// port: MissionManifest.GetFromShortName
#[crate::probe::hit]
pub fn get_from_short_name(m: &MissionManifest, shortname: &str) -> Option<usize> {
    m.mission_list.as_ref()?.iter().position(|e| e.as_ref().is_some_and(|(_, s)| s == shortname))
}
