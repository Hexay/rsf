//! `BaseAIBrain`'s `IAIGroupable` side: forming, joining and leaving groups. Other brains are
//! reached through [`LifeHost`]'s `other_*` calls.

use rsf_ai::math::V3;

use crate::brain::Core;
use crate::brain_life::{Life, LifeHost};

/// port: BaseAIBrain.InGroup
pub fn in_group(life: &Life) -> bool {
    life.group.is_grouped
}

/// port: BaseAIBrain.UpdateGroup
pub fn update_group(core: &mut Core, life: &mut Life, h: &mut dyn LifeHost) {
    if !h.groups_enabled() || life.group.max_group_size <= 0 || in_group(life) {
        return;
    }
    let friendlies = h.groupable_friendlies();
    if friendlies.is_empty() {
        return;
    }
    let mut first_free = None;
    for f in friendlies {
        if h.other_in_group(f) && h.other_add_member(f, core.owner) {
            break;
        }
        if first_free.is_none() && !h.other_in_group(f) {
            first_free = Some(f);
        }
    }
    if !in_group(life)
        && let Some(f) = first_free
    {
        add_member(core, life, h, f);
    }
}

/// port: BaseAIBrain.AddMember
pub fn add_member(core: &mut Core, life: &mut Life, h: &mut dyn LifeHost, member: u64) -> bool {
    let g = &mut life.group;
    if g.is_grouped && !g.is_group_leader {
        return g.group_leader.is_some_and(|l| h.other_add_member(l, member));
    }
    if g.max_group_size <= 0 {
        return false;
    }
    if g.members.contains(&member) {
        return true;
    }
    if g.members.len() as i32 + 1 >= g.max_group_size {
        return false;
    }
    g.members.push(member);
    g.is_grouped = true;
    g.is_group_leader = true;
    g.group_leader = Some(core.owner);
    let rt = h.realtime();
    core.memory.entity.set(Some(core.owner), 6, rt);
    h.other_join_group(member, core.owner, core.owner);
    true
}

/// port: BaseAIBrain.JoinGroup
pub fn join_group(core: &mut Core, life: &mut Life, realtime: f32, leader: u64, leader_entity: u64) {
    core.memory.entity.set(Some(leader_entity), 6, realtime);
    life.group.group_leader = Some(leader);
    life.group.is_group_leader = false;
    life.group.is_grouped = true;
}

/// port: BaseAIBrain.SetGroupRoamRootPosition
pub fn set_group_roam_root_position(core: &mut Core, life: &Life, h: &mut dyn LifeHost, root: V3) {
    if life.group.is_group_leader {
        for &m in &life.group.members {
            h.other_set_group_roam_root(m, root);
        }
    }
    let rt = h.realtime();
    core.memory.position.set(Some(root), 5, rt);
}

/// port: BaseAIBrain.LeaveGroup
pub fn leave_group(core: &mut Core, life: &mut Life, h: &mut dyn LifeHost) {
    if !in_group(life) {
        return;
    }
    if life.group.is_group_leader {
        let Some(&heir) = life.group.members.first() else { return };
        remove_member(life, h, heir);
        for i in (0..life.group.members.len()).rev() {
            let m = life.group.members[i];
            if m != heir {
                remove_member(life, h, m);
                h.other_add_member(heir, m);
            }
        }
        life.group.members.clear();
    } else if let Some(l) = life.group.group_leader {
        h.other_remove_member(l, core.owner);
    }
}

/// port: BaseAIBrain.RemoveMember
pub fn remove_member(life: &mut Life, h: &mut dyn LifeHost, member: u64) {
    let g = &mut life.group;
    if !g.is_group_leader {
        return;
    }
    let Some(i) = g.members.iter().position(|&m| m == member) else { return };
    g.members.remove(i);
    h.other_set_ungrouped(member);
    if g.members.is_empty() {
        set_ungrouped(life);
    }
}

/// port: BaseAIBrain.SetUngrouped
pub fn set_ungrouped(life: &mut Life) {
    life.group.is_grouped = false;
    life.group.is_group_leader = false;
    life.group.group_leader = None;
}
