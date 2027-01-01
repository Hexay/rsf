//! Asked by `main` before a live server's world loads: can PhysX, on by default, run here?
//! docs/server/PHYSX.md § The switch.

use crate::config::ServerConfig;

/// PhysX off, with the reason in the log, where it can't run: the server starts as with `rsf.physx 0`.
pub fn off_if_unusable(cfg: &mut ServerConfig) {
    let why = if !cfg!(feature = "physx") {
        Some("this server was built without the cargo feature `physx`".to_owned())
    } else if cfg.physx || cfg.physx_thrown {
        unusable(cfg)
    } else {
        None
    };
    if let Some(why) = why {
        (cfg.physx, cfg.physx_rides, cfg.physx_thrown) = (false, false, false);
        tracing::warn!("physx: {why}; starting without PhysX, as with rsf.physx 0: no vehicle has a Rigidbody, dropped items fall as spheres");
    } else if cfg.physx {
        tracing::info!("physx: on, rides {} (rsf.physx 0 turns it off)", if cfg.physx_rides { "on" } else { "off" });
    } else {
        tracing::info!("physx: off (rsf.physx 0)");
    }
}

#[cfg(feature = "physx")]
fn unusable(cfg: &ServerConfig) -> Option<String> {
    super::physx::empty_scene(cfg).err()
}

#[cfg(not(feature = "physx"))]
fn unusable(_: &ServerConfig) -> Option<String> {
    None
}
