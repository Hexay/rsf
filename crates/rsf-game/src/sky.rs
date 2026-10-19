//! A generated gradient sky cubemap (ground, horizon, zenith) feeding Bevy's runtime-filtered
//! environment light, so metals have something to reflect. No game assets involved.

use bevy::asset::RenderAssetUsages;
use bevy::image::Image;
use bevy::render::render_resource::{
    Extent3d, TextureDimension, TextureFormat, TextureViewDescriptor, TextureViewDimension,
};

const FACE: u32 = 64;

/// sRGB colours by height: below the horizon, at it, straight up.
const GROUND: [f32; 3] = [0.30, 0.27, 0.23];
const HORIZON: [f32; 3] = [0.85, 0.87, 0.88];
const ZENITH: [f32; 3] = [0.36, 0.53, 0.78];

/// World direction of a cube texel; `u`, `v` in -1..1 (right, down), wgpu face order.
fn direction(face: u32, u: f32, v: f32) -> [f32; 3] {
    match face {
        0 => [1.0, -v, -u],
        1 => [-1.0, -v, u],
        2 => [u, 1.0, v],
        3 => [u, -1.0, -v],
        4 => [u, -v, 1.0],
        _ => [-u, -v, -1.0],
    }
}

fn lerp(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

/// The sky colour (sRGB) for a direction's normalised height `y`.
pub fn sky_color(y: f32) -> [f32; 3] {
    if y < 0.0 {
        lerp(HORIZON, GROUND, (-y * 6.0).min(1.0))
    } else {
        lerp(HORIZON, ZENITH, y.sqrt())
    }
}

pub fn sky_cubemap() -> Image {
    let mut data = Vec::with_capacity((FACE * FACE * 4 * 6) as usize);
    for face in 0..6 {
        for y in 0..FACE {
            for x in 0..FACE {
                let u = (x as f32 + 0.5) / FACE as f32 * 2.0 - 1.0;
                let v = (y as f32 + 0.5) / FACE as f32 * 2.0 - 1.0;
                let [dx, dy, dz] = direction(face, u, v);
                let len = (dx * dx + dy * dy + dz * dz).sqrt();
                let c = sky_color(dy / len);
                data.extend(c.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8));
                data.push(255);
            }
        }
    }
    let mut image = Image::new(
        Extent3d {
            width: FACE,
            height: FACE,
            depth_or_array_layers: 6,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.texture_view_descriptor = Some(TextureViewDescriptor {
        dimension: Some(TextureViewDimension::Cube),
        ..Default::default()
    });
    image
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn faces_point_where_wgpu_expects() {
        assert_eq!(direction(2, 0.0, 0.0), [0.0, 1.0, 0.0]);
        assert_eq!(direction(3, 0.0, 0.0), [0.0, -1.0, 0.0]);
        assert!(
            direction(0, 0.0, -1.0)[1] > 0.0,
            "top row of a side face looks up"
        );
        let near = |a: [f32; 3], b: [f32; 3]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-6);
        assert!(near(sky_color(1.0), ZENITH));
        assert!(near(sky_color(-1.0), GROUND));
        assert!(near(sky_color(0.0), HORIZON));
    }
}
