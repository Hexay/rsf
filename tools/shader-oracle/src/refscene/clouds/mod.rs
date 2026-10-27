//! Rust's volumetric clouds with the client's own compute kernels, on rsf-game's inputs: the
//! weather and cirrus maps (CloudWeatherGen), the cloud ambient (CloudAmbientSample), the cloud
//! shadow map (CloudShadowMarch), the far-field atmosphere (AtmosphereFarField) and the cloud
//! march at full resolution (CloudMarch, one pass: no temporal upscale), for the TOD Scattering
//! composite (`sky::run` with `_HasVClouds`). Shader globals come from inputs.json under their
//! vanilla names (rsf-game `sky::clouds::globals`); prefixed keys (`prev:`, `cirrus:`,
//! `cirrus_prev:`) feed the four weather maps the WeatherLerp kernel fades, `name#i` keys are
//! matrix columns.

pub(crate) mod kernel;

use super::camera::{CameraMats, inverse};
use super::globals::SceneGlobals;
use crate::assets::Res;
use crate::d3d::compute::{self, Storage, Structured};
use crate::d3d::device::Dx;
use crate::d3d::readback::RtFormat;
use crate::scene::{IDENTITY, Target};
use crate::values;
use kernel::{Io, Kernel};
use rsf_assets::Resolver;
use rsf_assets::sky::clouds as data;
use rsf_assets::typed::TextureSettings;
use std::collections::HashMap;
use windows::Win32::Graphics::Direct3D11::{ID3D11ShaderResourceView, ID3D11UnorderedAccessView};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_FORMAT_R16G16B16A16_UNORM, DXGI_FORMAT_R32_FLOAT,
};

/// Weather and cirrus maps: the kernels' texel size is 1/512.
const WEATHER_SIZE: u32 = 512;

/// The textures the Scattering composite binds, and what the passes export.
pub struct CloudFrame {
    pub views: HashMap<String, ID3D11ShaderResourceView>,
    pub tex_size: (u32, u32),
    pub cloud: Target,
    pub far_field: Target,
    /// The faded weather map and the cloud shadow map.
    pub weather: Target,
    pub shadow: Target,
    pub ambient: [f32; 3],
}

fn sampler(filter_mode: i32, wrap: i32) -> TextureSettings {
    TextureSettings {
        filter_mode,
        aniso: 1,
        mip_bias: 0.0,
        wrap_u: wrap,
        wrap_v: wrap,
        wrap_w: wrap,
    }
}

/// Matrix globals arrive as `name#0..3` (columns).
fn assemble_matrices(g: &mut SceneGlobals, names: &[&str]) {
    for n in names {
        let cols: Option<Vec<[f32; 4]>> = (0..4).map(|i| g.get(&format!("{n}#{i}")).map(|v| v[0])).collect();
        if let Some(c) = cols {
            g.set(n, c);
        }
    }
}

fn first<'k>(ks: &'k [Kernel], name: &str) -> Res<&'k Kernel> {
    ks.iter().find(|k| k.name == name).ok_or_else(|| format!("no kernel {name}").into())
}

struct Resources {
    srv: HashMap<&'static str, (ID3D11ShaderResourceView, TextureSettings)>,
    uav: HashMap<&'static str, ID3D11UnorderedAccessView>,
}

impl Resources {
    fn io<'a>(&'a self, globals: values::Globals<'a>) -> Io<'a> {
        Io {
            globals,
            srv: &self.srv,
            uav: &self.uav,
        }
    }
}

fn store(r: &mut Resources, srv_name: &'static str, s: &Storage, uav_name: &'static str, smp: TextureSettings) {
    r.srv.insert(srv_name, (s.srv.clone(), smp));
    r.uav.insert(uav_name, s.uav.clone());
}

/// None when inputs.json has no cloud globals (an rsf-game run without clouds).
pub fn run(dx: &Dx, res: &Resolver<'_>, base: &SceneGlobals, cam: &CameraMats) -> Res<Option<CloudFrame>> {
    if base.get("_Coverage").is_none() {
        return Ok(None);
    }
    let mut g = base.clone();
    assemble_matrices(&mut g, &["_ShadowInvViewProjMatrix", "_CloudShadowViewProj"]);
    let inv_vp = values::mat(inverse(&cam.view_proj));
    g.set("_CamProjInv", inv_vp.clone());
    g.set("_CameraInvViewProj", inv_vp);
    g.set("TOD_World2Sky", values::mat(IDENTITY));
    g.set("_CamPos", vec![[cam.pos[0], cam.pos[1], cam.pos[2], 0.0]]);
    let (w, h) = (cam.width, cam.height);
    let cloud_data = data::load(res)?;
    let noise = |t: Option<_>, what: &str| -> Res<ID3D11ShaderResourceView> {
        let n = data::noise_texture(res, t.ok_or(format!("no {what}"))?)?;
        compute::texture_rgba8(dx, n.width, n.height, n.depth, &n.mips)
    };
    let mut r = Resources { srv: HashMap::new(), uav: HashMap::new() };
    let (linear_wrap, point_wrap) = (sampler(2, 0), sampler(0, 0));
    r.srv.insert("_DetailNoise", (noise(cloud_data.detail_noise, "DetailNoise")?, linear_wrap));
    r.srv.insert("_BlueNoise", (noise(cloud_data.blue_noise, "BlueNoise")?, point_wrap));
    let half = DXGI_FORMAT_R16G16B16A16_FLOAT;
    let weather_k = kernel::load(res, "CloudWeatherGen")?;
    let ws = [WEATHER_SIZE, WEATHER_SIZE, 1];
    // The client's weather maps are RG16 UNORM: the stores clamp to [0, 1].
    let map = || compute::storage_2d(dx, WEATHER_SIZE, WEATHER_SIZE, DXGI_FORMAT_R16G16B16A16_UNORM);
    let mut faded = Vec::new();
    for (kern, target, prev) in [("WeatherGen", "", "prev:"), ("WeatherGenCirrus", "cirrus:", "cirrus_prev:")] {
        let (a, b, out) = (map()?, map()?, map()?);
        for (m, prefix) in [(&b, target), (&a, prev)] {
            r.uav.insert("_OutputImage", m.uav.clone());
            let pg = |n: &str| g.get(&format!("{prefix}{n}")).or_else(|| g.get(n));
            kernel::run(dx, first(&weather_k, kern)?, &r.io(&pg), ws)?;
        }
        r.uav.insert("_LerpSourceImage", a.uav.clone());
        r.uav.insert("_LerpTargetImage", b.uav.clone());
        r.uav.insert("_OutputImage", out.uav.clone());
        kernel::run(dx, first(&weather_k, "WeatherLerp")?, &r.io(&|n| g.get(n)), ws)?;
        faded.push(out);
    }
    r.srv.insert("_VolumeCloudsWeatherMap", (faded[0].srv.clone(), linear_wrap));
    r.srv.insert("_CirrusWeatherMap", (faded[1].srv.clone(), linear_wrap));

    let ambient: Structured = compute::structured(dx, 1)?;
    r.uav.insert("_CloudAmbientLight", ambient.uav.clone());
    kernel::run(dx, &kernel::load(res, "CloudAmbientSample")?[0], &r.io(&|n| g.get(n)), [1, 1, 1])?;
    r.srv.insert("_CloudAmbientLight", (ambient.srv.clone(), linear_wrap));

    let shadow_size = g.get("rsfCloudShadowSize").map_or(256, |v| v[0][0] as u32).max(8);
    let march_steps = g.get("_StepCount");
    if let Some(n) = g.get("rsfCloudShadowSteps") {
        g.set("_StepCount", n);
    }
    // Format not traced in the client; half floats, as rsf-game's (rgba16float).
    let shadow = compute::storage_2d(dx, shadow_size, shadow_size, half)?;
    g.set("_OutputImageSize", vec![[shadow_size as f32, shadow_size as f32, 0.0, 0.0]]);
    store(&mut r, "_CloudShadowMap", &shadow, "_OutputImage", sampler(1, 1));
    kernel::run(dx, &kernel::load(res, "CloudShadowMarch")?[0], &r.io(&|n| g.get(n)), [shadow_size, shadow_size, 1])?;
    if let Some(n) = march_steps {
        g.set("_StepCount", n);
    }

    let ff_size = 128;
    let far = compute::storage_2d(dx, ff_size, ff_size, half)?;
    g.set("_OutputImageSize", vec![[ff_size as f32, ff_size as f32, 0.0, 0.0]]);
    store(&mut r, "_FarFieldAtmosphere", &far, "_OutputImage", sampler(1, 1));
    kernel::run(dx, &kernel::load(res, "AtmosphereFarField")?[0], &r.io(&|n| g.get(n)), [ff_size, ff_size, 1])?;

    let cloud = compute::storage_2d(dx, w, h, half)?;
    let depth = compute::storage_2d(dx, w, h, DXGI_FORMAT_R32_FLOAT)?;
    g.set("_OutputImageSize", vec![[w as f32, h as f32, 0.0, 0.0]]);
    g.set("_SizeDivisor", vec![[1.0, 0.0, 0.0, 0.0]]);
    g.set("_CurrBlockOffsetX", vec![[0.0; 4]]);
    g.set("_CurrBlockOffsetY", vec![[0.0; 4]]);
    g.set("_RenderType", vec![[0.0; 4]]);
    store(&mut r, "_VolumeCloudTex", &cloud, "_OutputImage", sampler(1, 1));
    r.uav.insert("_CloudDepthBuffer", depth.uav.clone());
    kernel::run(dx, &kernel::load(res, "CloudMarch")?[0], &r.io(&|n| g.get(n)), [w, h, 1])?;

    let views = r.srv.iter().map(|(k, (v, _))| (k.to_string(), v.clone())).collect();
    let amb = compute::read_structured(dx, &ambient, 1)?[0];
    Ok(Some(CloudFrame {
        views,
        tex_size: (w, h),
        cloud: compute::read_storage(dx, &cloud, RtFormat::Rgba16f)?,
        far_field: compute::read_storage(dx, &far, RtFormat::Rgba16f)?,
        weather: compute::read_storage(dx, &faded[0], RtFormat::Rgba16Unorm)?,
        shadow: compute::read_storage(dx, &shadow, RtFormat::Rgba16f)?,
        ambient: amb,
    }))
}
