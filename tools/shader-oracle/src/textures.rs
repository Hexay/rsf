//! Material textures as scene images (top mip of each layer), through rsf-assets' upload path:
//! the reference side gets Unity's bytes as stored (`Role::Color`, BC native, normal maps still
//! DXT5nm/BC5), our side whatever role rsf-game's mapping asked for. Plus Unity's built-in
//! default textures for unbound slots.

use crate::assets::Res;
use crate::scene::{Image, ImageKind};
use rsf_assets::serialized::CLASS_TEXTURE2D;
use rsf_assets::typed::{TexEnv, Texture2D};
use rsf_assets::upload::{self, GpuTexture, Kind, Role};
use rsf_assets::{Resolver, SectionId};

pub fn from_gpu(t: GpuTexture) -> Image {
    let chain = t.format.chain_bytes(t.width, t.height, t.mips);
    let mut img = Image {
        name: t.name,
        kind: match t.kind {
            Kind::D2 => ImageKind::D2,
            Kind::Cube => ImageKind::Cube,
            Kind::Array => ImageKind::Array,
        },
        width: t.width,
        height: t.height,
        layers: t.layers,
        format: t.format,
        srgb: t.srgb,
        data: Vec::new(),
    };
    let top = img.layer_bytes();
    for l in 0..t.layers as usize {
        img.data
            .extend_from_slice(&t.data[l * chain..l * chain + top]);
    }
    img
}

/// A material's texture slot as an image (Texture2D only).
pub fn load(res: &Resolver<'_>, from: SectionId, env: &TexEnv, role: Role) -> Res<Image> {
    let at = res
        .resolve(from, env.texture)?
        .ok_or("texture reference unresolved")?;
    if at.object.class_id != CLASS_TEXTURE2D {
        return Err(format!("texture class {} not supported", at.object.class_id).into());
    }
    let t: Texture2D<'_> = res.typed(at)?;
    Ok(from_gpu(upload::texture2d(
        &t,
        res.bundle(at.section),
        role,
    )?))
}

/// Unity's built-in default texture `name` (`white`, `black`, `gray`/`grey`, `bump`, `red`,
/// empty = gray) of dimension `dim` (2 = 2D, 4 = cube, 5 = 2D array).
pub fn builtin(name: &str, dim: i32) -> Image {
    // gray is sRGB 0.5; bump is (0.5, 0.5, 1, 1) so both DXT5nm and BC5 unpacking give +z.
    let (rgba, srgb) = match name {
        "white" => ([255, 255, 255, 255], false),
        "black" => ([0, 0, 0, 0], false),
        "bump" => ([128, 128, 255, 255], false),
        "red" => ([255, 0, 0, 255], false),
        "linearGray" => ([128, 128, 128, 128], false),
        _ => ([128, 128, 128, 255], true),
    };
    let mut img = Image::solid(name, rgba, srgb);
    match dim {
        4 => {
            img.kind = ImageKind::Cube;
            img.layers = 6;
        }
        5 => img.kind = ImageKind::Array,
        _ => {}
    }
    img.data = rgba.repeat(img.layers as usize);
    img
}
