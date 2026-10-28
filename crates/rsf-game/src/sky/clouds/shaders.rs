//! The cloud shader modules under fixed handles (UUID range ...7a4x is the clouds': handle UUIDs
//! collide silently) and embedded paths = WESL modules `rsf_game::<stem>`.

use bevy::asset::{Assets, Handle, uuid_handle};
use bevy::shader::Shader;

pub const COMMON: Handle<Shader> = uuid_handle!("6f1f8f4e-3c55-4b8a-9c39-5b2b8f0f7a40");
pub const WEATHER: Handle<Shader> = uuid_handle!("6f1f8f4e-3c55-4b8a-9c39-5b2b8f0f7a41");
pub const AMBIENT: Handle<Shader> = uuid_handle!("6f1f8f4e-3c55-4b8a-9c39-5b2b8f0f7a42");
pub const DENSITY: Handle<Shader> = uuid_handle!("6f1f8f4e-3c55-4b8a-9c39-5b2b8f0f7a43");
pub const MARCH: Handle<Shader> = uuid_handle!("6f1f8f4e-3c55-4b8a-9c39-5b2b8f0f7a44");
pub const SHADOW: Handle<Shader> = uuid_handle!("6f1f8f4e-3c55-4b8a-9c39-5b2b8f0f7a45");
pub const FAR_FIELD: Handle<Shader> = uuid_handle!("6f1f8f4e-3c55-4b8a-9c39-5b2b8f0f7a46");
pub const LERP: Handle<Shader> = uuid_handle!("6f1f8f4e-3c55-4b8a-9c39-5b2b8f0f7a48");
pub const UPSCALE: Handle<Shader> = uuid_handle!("6f1f8f4e-3c55-4b8a-9c39-5b2b8f0f7a49");

macro_rules! module {
    ($h:expr, $stem:literal) => {
        (
            $h,
            concat!("embedded://rsf_game/", $stem, ".wesl"),
            include_str!(concat!("../../../assets/shaders/", $stem, ".wesl")),
        )
    };
}

const SHADERS: [(Handle<Shader>, &str, &str); 9] = [
    module!(UPSCALE, "rust_clouds_upscale"),
    module!(COMMON, "rust_clouds_common"),
    module!(WEATHER, "rust_clouds_weather"),
    module!(AMBIENT, "rust_clouds_ambient"),
    module!(DENSITY, "rust_clouds_density"),
    module!(MARCH, "rust_clouds_march"),
    module!(SHADOW, "rust_clouds_shadow"),
    module!(FAR_FIELD, "rust_clouds_farfield"),
    module!(LERP, "rust_clouds_lerp"),
];

/// Registers the cloud kernels' modules (the composite is `sky::cloud_composite`'s).
pub fn insert(shaders: &mut Assets<Shader>) {
    for (handle, path, source) in SHADERS {
        // Uuid handles never fail to insert.
        let _ = shaders.insert(&handle, Shader::from_wesl(source, path));
    }
}
