//! Graphic as a component: its colour, what it draws (an Image or a RawImage), what its CanvasRenderer was
//! handed, and the colour cross-fade a TweenRunner coroutine drives. Dirty flags and the rebuild:
//! graphic_rebuild.rs; property setters: graphic_set.rs.

use std::cell::Cell;

use rsf_unity::mathf;

use crate::effects::RawImage;
use crate::image::Image;
use crate::sprite::Texture;
use crate::stencil::{Masking, Material};
use crate::tree::{CompId, Kind, NodeId, Ui};
use crate::vertex_helper::VertexHelper;

/// `Color`, indexed r, g, b, a.
pub type Color = [f32; 4];

/// `ColorTween.ColorTweenMode`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ColorTweenMode {
    All,
    Rgb,
    Alpha,
}

/// `ColorTween` plus the `elapsedTime` local of the TweenRunner coroutine running it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ColorTween {
    start_color: Color,
    target_color: Color,
    mode: ColorTweenMode,
    duration: f32,
    elapsed_time: f32,
}

/// The concrete class: what `OnPopulateMesh` and `mainTexture` are.
#[derive(Clone, Debug, PartialEq)]
pub enum GraphicSource {
    Image(Image),
    RawImage(RawImage),
}

impl Default for GraphicSource {
    fn default() -> Self {
        GraphicSource::Image(Image::default())
    }
}

/// What the graphic's CanvasRenderer was handed: native state, with a count per call.
#[derive(Clone, Debug, Default)]
pub struct Rendered {
    /// `SetMesh`'s last mesh; none since a `Clear`.
    pub mesh: Option<VertexHelper>,
    /// `SetMaterial`'s and `SetTexture`'s last argument.
    pub material: Option<Material>,
    pub texture: Option<Texture>,
    pub has_pop_instruction: bool,
    pub pop_material_count: i32,
    /// `SetPopMaterial`'s last argument.
    pub pop_material: Option<Material>,
    pub meshes: u32,
    pub materials: u32,
    pub clears: u32,
}

#[derive(Clone, Debug)]
pub struct Graphic {
    /// `CanvasRenderer.GetColor()`: native state, white on a new renderer.
    pub renderer_color: Color,
    /// `m_ColorTweenRunner.m_Tween`; it outlives the coroutine it names.
    pub(crate) tween: Option<u64>,
    /// `Graphic.m_Color`
    pub color: Color,
    pub source: GraphicSource,
    /// `MaskableGraphic.m_Maskable`
    pub maskable: bool,
    pub verts_dirty: bool,
    pub material_dirty: bool,
    pub(crate) skip_layout_update: bool,
    pub(crate) skip_material_update: bool,
    /// `m_Canvas`, by node. A Cell: the `canvas` getter fills it.
    pub(crate) canvas: Cell<Option<NodeId>>,
    pub masking: Masking,
    pub rendered: Rendered,
}

impl Default for Graphic {
    fn default() -> Self {
        Self {
            renderer_color: [1.0; 4],
            tween: None,
            color: [1.0; 4],
            source: GraphicSource::default(),
            maskable: true,
            verts_dirty: false,
            material_dirty: false,
            skip_layout_update: false,
            skip_material_update: false,
            canvas: Cell::new(None),
            masking: Masking::default(),
            rendered: Rendered::default(),
        }
    }
}

impl Graphic {
    pub fn new(source: GraphicSource) -> Self {
        Self { source, ..Self::default() }
    }

    pub fn image(&self) -> Option<&Image> {
        match &self.source {
            GraphicSource::Image(image) => Some(image),
            GraphicSource::RawImage(_) => None,
        }
    }

    /// `Image.m_FillAmount`; 1 on a graphic that is no Image.
    pub fn fill_amount(&self) -> f32 {
        self.image().map_or(1.0, |image| image.fill_amount)
    }
}

/// port: Color.Lerp
pub(crate) fn color_lerp(a: Color, b: Color, t: f32) -> Color {
    let t = mathf::clamp01(t);
    [0, 1, 2, 3].map(|i| a[i] + (b[i] - a[i]) * t)
}

/// port: Color.Equals — `Single.Equals`: a NaN equals a NaN.
fn color_equals(a: Color, b: Color) -> bool {
    (0..4).all(|i| a[i] == b[i] || (a[i].is_nan() && b[i].is_nan()))
}

impl Ui {
    pub fn graphic(&self, c: CompId) -> &Graphic {
        match &self.comp(c).kind {
            Kind::Graphic(g) => g,
            _ => panic!("not a Graphic"),
        }
    }

    pub(crate) fn graphic_mut(&mut self, c: CompId) -> &mut Graphic {
        match &mut self.comp_mut(c).kind {
            Kind::Graphic(g) => g,
            _ => panic!("not a Graphic"),
        }
    }

    /// `GetComponent<Graphic>()`
    pub(crate) fn graphic_on(&self, node: NodeId) -> Option<CompId> {
        self.components_where(node, |k| matches!(k, Kind::Graphic(_))).first().copied()
    }

    /// `Graphic.color` of an Image or of a text.
    pub fn graphic_color(&self, c: CompId) -> Color {
        match &self.comp(c).kind {
            Kind::Text(t) => t.color,
            _ => self.graphic(c).color,
        }
    }

    /// port: Graphic.set_color
    /// port: SetPropertyUtility.SetColor
    pub fn graphic_set_color(&mut self, c: CompId, value: Color) {
        if let Kind::Text(_) = self.comp(c).kind {
            return self.text_set_color(c, value);
        }
        let current_value = &mut self.graphic_mut(c).color;
        if (0..4).all(|i| current_value[i] == value[i]) {
            return;
        }
        *current_value = value;
        self.graphic_set_vertices_dirty(c);
    }

    /// port: ColorTween.TweenValue
    fn color_tween_value(&mut self, c: CompId, tween: &ColorTween, float_percentage: f32) {
        let mut arg = color_lerp(tween.start_color, tween.target_color, float_percentage);
        match tween.mode {
            ColorTweenMode::Alpha => arg[..3].copy_from_slice(&tween.start_color[..3]),
            ColorTweenMode::Rgb => arg[3] = tween.start_color[3],
            ColorTweenMode::All => {}
        }
        self.graphic_mut(c).renderer_color = arg;
    }

    /// port: TweenRunner`1.Start — one MoveNext; false once the tween has run out.
    pub(crate) fn color_tween_step(&mut self, c: CompId, tween: &mut ColorTween) -> bool {
        if tween.elapsed_time < tween.duration {
            tween.elapsed_time += self.unscaled_delta_time;
            let float_percentage = mathf::clamp01(tween.elapsed_time / tween.duration);
            self.color_tween_value(c, tween, float_percentage);
            return true;
        }
        self.color_tween_value(c, tween, 1.0);
        false
    }

    /// port: TweenRunner`1.StopTween
    fn graphic_stop_tween(&mut self, c: CompId) {
        if let Some(id) = self.graphic_mut(c).tween.take() {
            self.stop_coroutine(id);
        }
    }

    /// port: TweenRunner`1.StartTween
    fn graphic_start_tween(&mut self, c: CompId, mut tween: ColorTween) {
        self.graphic_stop_tween(c);
        if !self.active_in_hierarchy(c.node) {
            self.color_tween_value(c, &tween, 1.0);
            return;
        }
        let id = self.next_routine_id();
        self.graphic_mut(c).tween = Some(id);
        if self.color_tween_step(c, &mut tween) {
            self.coroutines.push((c, id, crate::tree::Routine::ColorTween(tween)));
        }
    }

    /// port: Graphic.CrossFadeColor — always `ignoreTimeScale`.
    pub fn graphic_cross_fade_color(&mut self, c: CompId, target_color: Color, duration: f32, use_alpha: bool, use_rgb: bool) {
        if !(use_rgb || use_alpha) {
            return;
        }
        let start_color = self.graphic(c).renderer_color;
        if color_equals(start_color, target_color) {
            self.graphic_stop_tween(c);
            return;
        }
        let mode = match (use_rgb, use_alpha) {
            (true, true) => ColorTweenMode::All,
            (true, false) => ColorTweenMode::Rgb,
            _ => ColorTweenMode::Alpha,
        };
        self.graphic_start_tween(c, ColorTween { start_color, target_color, mode, duration, elapsed_time: 0.0 });
    }

    /// port: Graphic.CrossFadeAlpha
    /// port: Graphic.CreateColorFromAlpha
    pub fn graphic_cross_fade_alpha(&mut self, c: CompId, alpha: f32, duration: f32) {
        self.graphic_cross_fade_color(c, [0.0, 0.0, 0.0, alpha], duration, true, false);
    }
}
