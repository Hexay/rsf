//! The kernels' bind groups for this frame, in dispatch order with their workgroup counts.

use super::CloudGpu;
use super::pipeline::{CloudPipelines, Kernel, LerpUniform};
use crate::sky::clouds::{FAR_FIELD_SIZE, SHADOW_SIZE, WEATHER_SIZE};
use bevy::prelude::*;
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::*;
use bevy::render::renderer::RenderDevice;
use bevy::render::storage::GpuShaderBuffer;
use bevy::render::texture::GpuImage;

#[derive(Resource, Default)]
pub struct CloudBindGroups {
    pub groups: Vec<(Kernel, BindGroup, [u32; 3])>,
    pub weather_key: u64,
    /// Upscaled image, its last-frame snapshot, and their size.
    pub history: Option<(Texture, Texture, Extent3d)>,
}

fn uniform<T: ShaderType + encase::internal::WriteInto>(device: &RenderDevice, v: &T) -> Option<Buffer> {
    let mut bytes = encase::UniformBuffer::new(Vec::<u8>::new());
    bytes.write(v).ok()?;
    Some(device.create_buffer_with_data(&BufferInitDescriptor {
        label: Some("clouds uniform"),
        contents: bytes.as_ref(),
        usage: BufferUsages::UNIFORM,
    }))
}

fn groups(w: u32, h: u32) -> [u32; 3] {
    [w.div_ceil(8), h.div_ceil(8), 1]
}

pub fn prepare(
    gpu: Option<Res<CloudGpu>>,
    pipes: Option<Res<CloudPipelines>>,
    cache: Res<PipelineCache>,
    images: Res<RenderAssets<GpuImage>>,
    buffers: Res<RenderAssets<GpuShaderBuffer>>,
    device: Res<RenderDevice>,
    mut out: ResMut<CloudBindGroups>,
) {
    out.groups.clear();
    out.history = None;
    let (Some(gpu), Some(p)) = (gpu, pipes) else { return };
    let i = &gpu.images;
    let view = |h: &Handle<Image>| images.get(h).map(|g| g.texture_view.clone());
    let all = [
        &i.weather, &i.cirrus, &i.shadow, &i.far_field, &i.cloud, &i.depth, &i.detail_noise, &i.blue_noise, &i.upscaled,
        &i.prev,
    ];
    let (Some(maps), Some(v)) = (
        i.maps.iter().map(view).collect::<Option<Vec<_>>>(),
        all.map(view).into_iter().collect::<Option<Vec<_>>>(),
    ) else {
        return;
    };
    let [weather, cirrus, shadow, far, cloud, depth, detail, blue, upscaled, prev] = &v[..] else { return };
    let (Some(up_img), Some(prev_img)) = (images.get(&i.upscaled), images.get(&i.prev)) else { return };
    if up_img.size_2d() != gpu.full || prev_img.size_2d() != gpu.full {
        return;
    }
    let Some(ambient) = buffers.get(&gpu.ambient) else { return };
    let lerp_u = LerpUniform { t: Vec4::new(gpu.lerp_t, 0.0, 0.0, 0.0) };
    // `_OutputImageSize` is set per dispatch: each kernel gets its own copy of the uniform.
    let sized = |n: u32| {
        let mut c = gpu.clouds;
        c.output.x = n as f32;
        c.output.y = n as f32;
        uniform(&device, &c)
    };
    let (Some(cu), Some(su), Some(fu), Some(tu), Some(lu), Some(uu)) = (
        uniform(&device, &gpu.clouds),
        sized(SHADOW_SIZE),
        sized(FAR_FIELD_SIZE),
        uniform(&device, &gpu.tod),
        uniform(&device, &lerp_u),
        uniform(&device, &gpu.upscale),
    ) else {
        return;
    };
    let Some(mu) = gpu.maps.iter().map(|m| uniform(&device, m)).collect::<Option<Vec<_>>>() else { return };
    let bg = |l: &BindGroupLayoutDescriptor, label: &'static str, e: &[BindGroupEntry]| {
        device.create_bind_group(label, &cache.get_bind_group_layout(l), e)
    };
    let amb = ambient.buffer.as_entire_binding();
    let ws = groups(WEATHER_SIZE, WEATHER_SIZE);
    let mut g = Vec::new();
    for (k, (u, m)) in mu.iter().zip(&maps).enumerate() {
        let kernel = if k < 2 { Kernel::Weather } else { Kernel::Cirrus };
        g.push((kernel, bg(&p.weather, "clouds_weather", &BindGroupEntries::sequential((u.as_entire_binding(), m))), ws));
    }
    for (src, tgt, faded) in [(&maps[1], &maps[0], weather), (&maps[3], &maps[2], cirrus)] {
        let e = BindGroupEntries::sequential((lu.as_entire_binding(), src, tgt, faded));
        g.push((Kernel::Lerp, bg(&p.lerp, "clouds_lerp", &e), ws));
    }
    let e = BindGroupEntries::sequential((tu.as_entire_binding(), amb.clone()));
    g.push((Kernel::Ambient, bg(&p.ambient, "clouds_ambient", &e), [1, 1, 1]));
    let e = BindGroupEntries::sequential((su.as_entire_binding(), weather, detail, &p.linear_repeat, &p.mip_repeat, shadow));
    g.push((Kernel::Shadow, bg(&p.shadow, "clouds_shadow", &e), groups(SHADOW_SIZE, SHADOW_SIZE)));
    let e = BindGroupEntries::sequential((
        fu.as_entire_binding(),
        tu.as_entire_binding(),
        amb,
        shadow,
        &p.linear_clamp,
        far,
    ));
    g.push((Kernel::FarField, bg(&p.far_field, "clouds_far_field", &e), groups(FAR_FIELD_SIZE, FAR_FIELD_SIZE)));
    let e = BindGroupEntries::sequential((
        cu.as_entire_binding(),
        weather,
        detail,
        cirrus,
        blue,
        &p.linear_repeat,
        &p.mip_repeat,
        &p.linear_repeat,
        &p.point_repeat,
        cloud,
        depth,
    ));
    g.push((Kernel::March, bg(&p.march, "clouds_march", &e), groups(gpu.size.x, gpu.size.y)));
    let e = BindGroupEntries::sequential((uu.as_entire_binding(), depth, prev, cloud, &p.linear_clamp, upscaled));
    g.push((Kernel::Upscale, bg(&p.upscale, "clouds_upscale", &e), groups(gpu.full.x, gpu.full.y)));
    out.groups = g;
    out.history = Some((up_img.texture.clone(), prev_img.texture.clone(), up_img.texture_descriptor.size));
    out.weather_key = gpu.weather_key;
}
