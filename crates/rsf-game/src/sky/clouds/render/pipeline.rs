//! The cloud kernels' compute pipelines: one bind group layout per kernel (binding order of its
//! WESL module), the samplers vanilla's textures use, and the queued pipeline ids.

use super::super::shaders;
use super::super::uniform::{CloudsUniform, TodUniform, UpscaleUniform, WeatherUniform};
use bevy::prelude::*;
use bevy::render::render_resource::binding_types::{
    sampler, storage_buffer_read_only_sized, storage_buffer_sized, texture_2d, texture_3d,
    texture_storage_2d, uniform_buffer,
};
use bevy::render::render_resource::*;
use bevy::render::renderer::RenderDevice;
use bevy::shader::Shader;

pub const HALF: TextureFormat = TextureFormat::Rgba16Float;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Kernel {
    Weather,
    Cirrus,
    Lerp,
    Ambient,
    Shadow,
    FarField,
    March,
    /// Runs after the history copy (render/mod.rs).
    Upscale,
}

impl Kernel {
    /// Weather maps are only regenerated when their inputs change.
    pub fn is_weather_map(self) -> bool {
        matches!(self, Kernel::Weather | Kernel::Cirrus | Kernel::Lerp)
    }
}

/// `rust_clouds_lerp.wesl`'s uniform.
#[derive(Clone, Copy, Default, ShaderType)]
pub struct LerpUniform {
    pub t: Vec4,
}

#[derive(Resource)]
pub struct CloudPipelines {
    pub weather: BindGroupLayoutDescriptor,
    pub lerp: BindGroupLayoutDescriptor,
    pub ambient: BindGroupLayoutDescriptor,
    pub shadow: BindGroupLayoutDescriptor,
    pub far_field: BindGroupLayoutDescriptor,
    pub march: BindGroupLayoutDescriptor,
    pub upscale: BindGroupLayoutDescriptor,
    pub linear_repeat: Sampler,
    pub mip_repeat: Sampler,
    pub point_repeat: Sampler,
    pub linear_clamp: Sampler,
    pub ids: Vec<(Kernel, CachedComputePipelineId)>,
}

impl CloudPipelines {
    pub fn get<'a>(&self, cache: &'a PipelineCache, k: Kernel) -> Option<&'a ComputePipeline> {
        let id = self.ids.iter().find(|(x, _)| *x == k)?.1;
        cache.get_compute_pipeline(id)
    }
}

fn sampler_of(device: &RenderDevice, filter: FilterMode, mips: bool, address: AddressMode) -> Sampler {
    device.create_sampler(&SamplerDescriptor {
        address_mode_u: address,
        address_mode_v: address,
        address_mode_w: address,
        mag_filter: filter,
        min_filter: filter,
        mipmap_filter: if mips { MipmapFilterMode::Linear } else { MipmapFilterMode::Nearest },
        ..default()
    })
}

pub fn init(mut commands: Commands, device: Res<RenderDevice>, cache: Res<PipelineCache>) {
    let f = TextureSampleType::Float { filterable: true };
    let c = ShaderStages::COMPUTE;
    let write = StorageTextureAccess::WriteOnly;
    let layout = |name: &'static str, e: &[BindGroupLayoutEntry]| BindGroupLayoutDescriptor::new(name, e);
    let weather = layout(
        "clouds_weather",
        &BindGroupLayoutEntries::sequential(c, (uniform_buffer::<WeatherUniform>(false), texture_storage_2d(HALF, write))),
    );
    let lerp = layout(
        "clouds_lerp",
        &BindGroupLayoutEntries::sequential(
            c,
            (
                uniform_buffer::<LerpUniform>(false),
                texture_2d(TextureSampleType::Float { filterable: false }),
                texture_2d(TextureSampleType::Float { filterable: false }),
                texture_storage_2d(HALF, write),
            ),
        ),
    );
    let ambient = layout(
        "clouds_ambient",
        &BindGroupLayoutEntries::sequential(c, (uniform_buffer::<TodUniform>(false), storage_buffer_sized(false, None))),
    );
    let march = layout(
        "clouds_march",
        &BindGroupLayoutEntries::sequential(
            c,
            (
                uniform_buffer::<CloudsUniform>(false),
                texture_2d(f),
                texture_3d(f),
                texture_2d(f),
                texture_2d(f),
                sampler(SamplerBindingType::Filtering),
                sampler(SamplerBindingType::Filtering),
                sampler(SamplerBindingType::Filtering),
                sampler(SamplerBindingType::Filtering),
                texture_storage_2d(HALF, write),
                texture_storage_2d(TextureFormat::R32Float, write),
            ),
        ),
    );
    let shadow = layout(
        "clouds_shadow",
        &BindGroupLayoutEntries::sequential(
            c,
            (
                uniform_buffer::<CloudsUniform>(false),
                texture_2d(f),
                texture_3d(f),
                sampler(SamplerBindingType::Filtering),
                sampler(SamplerBindingType::Filtering),
                texture_storage_2d(HALF, write),
            ),
        ),
    );
    let far_field = layout(
        "clouds_far_field",
        &BindGroupLayoutEntries::sequential(
            c,
            (
                uniform_buffer::<CloudsUniform>(false),
                uniform_buffer::<TodUniform>(false),
                storage_buffer_read_only_sized(false, None),
                texture_2d(f),
                sampler(SamplerBindingType::Filtering),
                texture_storage_2d(HALF, write),
            ),
        ),
    );
    let upscale = layout(
        "clouds_upscale",
        &BindGroupLayoutEntries::sequential(
            c,
            (
                uniform_buffer::<UpscaleUniform>(false),
                texture_2d(TextureSampleType::Float { filterable: false }),
                texture_2d(f),
                texture_2d(f),
                sampler(SamplerBindingType::Filtering),
                texture_storage_2d(HALF, write),
            ),
        ),
    );
    let queue = |k: Kernel, l: &BindGroupLayoutDescriptor, shader: Handle<Shader>, entry: &'static str| {
        let id = cache.queue_compute_pipeline(ComputePipelineDescriptor {
            label: Some(format!("clouds_{entry}").into()),
            layout: vec![l.clone()],
            immediate_size: 0,
            shader,
            shader_defs: vec![],
            entry_point: Some(entry.into()),
            zero_initialize_workgroup_memory: true,
            constants: vec![],
        });
        (k, id)
    };
    let ids = vec![
        queue(Kernel::Weather, &weather, shaders::WEATHER, "weather_gen"),
        queue(Kernel::Cirrus, &weather, shaders::WEATHER, "weather_gen_cirrus"),
        queue(Kernel::Lerp, &lerp, shaders::LERP, "weather_lerp"),
        queue(Kernel::Ambient, &ambient, shaders::AMBIENT, "ambient_sample"),
        queue(Kernel::Shadow, &shadow, shaders::SHADOW, "shadow_march"),
        queue(Kernel::FarField, &far_field, shaders::FAR_FIELD, "far_field"),
        queue(Kernel::March, &march, shaders::MARCH, "march"),
        queue(Kernel::Upscale, &upscale, shaders::UPSCALE, "upscale"),
    ];
    commands.insert_resource(CloudPipelines {
        weather,
        lerp,
        ambient,
        shadow,
        far_field,
        march,
        upscale,
        linear_repeat: sampler_of(&device, FilterMode::Linear, false, AddressMode::Repeat),
        mip_repeat: sampler_of(&device, FilterMode::Linear, true, AddressMode::Repeat),
        point_repeat: sampler_of(&device, FilterMode::Nearest, false, AddressMode::Repeat),
        linear_clamp: sampler_of(&device, FilterMode::Linear, false, AddressMode::ClampToEdge),
        ids,
    });
}
