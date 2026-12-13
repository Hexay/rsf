//! UnityEngine.UI's components from their serialized fields (C# names, as rsf-ugui's vector tests read them).

use rsf_ugui::scroll_math::MovementType;
use rsf_ugui::*;

use crate::fields::{Fields, set};

pub const GRAPHICS: &[&str] = &["Image", "RawImage"];

fn rect_offset(v: [i32; 4]) -> RectOffset {
    RectOffset { left: v[0], right: v[1], top: v[2], bottom: v[3] }
}

fn group(f: &mut Fields<'_>, class: &str) -> LayoutGroup {
    let mut group = LayoutGroup::new(GroupKind::Grid(GridLayoutGroup::default()));
    set(&mut group.padding, f.offset("m_Padding").map(rect_offset));
    set(&mut group.child_alignment, f.pick("m_ChildAlignment", &[0, 1, 2, 3, 4, 5, 6, 7, 8]));
    if class == "GridLayoutGroup" {
        let mut grid = GridLayoutGroup::default();
        set(&mut grid.start_corner, f.pick("m_StartCorner", &[0, 1, 2, 3]));
        set(&mut grid.start_axis_horizontal, f.pick("m_StartAxis", &[true, false]));
        set(&mut grid.cell_size, f.xy("m_CellSize"));
        set(&mut grid.spacing, f.xy("m_Spacing"));
        set(&mut grid.constraint, f.pick("m_Constraint", &[Constraint::Flexible, Constraint::FixedColumnCount, Constraint::FixedRowCount]));
        set(&mut grid.constraint_count, f.int("m_ConstraintCount"));
        group.kind = GroupKind::Grid(grid);
    } else {
        let mut hv = HorizontalOrVerticalLayoutGroup::new(class == "VerticalLayoutGroup");
        set(&mut hv.spacing, f.float("m_Spacing"));
        set(&mut hv.child_force_expand_width, f.flag("m_ChildForceExpandWidth"));
        set(&mut hv.child_force_expand_height, f.flag("m_ChildForceExpandHeight"));
        set(&mut hv.child_control_width, f.flag("m_ChildControlWidth"));
        set(&mut hv.child_control_height, f.flag("m_ChildControlHeight"));
        set(&mut hv.child_scale_width, f.flag("m_ChildScaleWidth"));
        set(&mut hv.child_scale_height, f.flag("m_ChildScaleHeight"));
        set(&mut hv.reverse_arrangement, f.flag("m_ReverseArrangement"));
        group.kind = GroupKind::HorizontalOrVertical(hv);
    }
    group
}

fn layout_element(f: &mut Fields<'_>) -> LayoutElement {
    let mut e = LayoutElement::default();
    set(&mut e.ignore_layout, f.flag("m_IgnoreLayout"));
    set(&mut e.min_width, f.float("m_MinWidth"));
    set(&mut e.min_height, f.float("m_MinHeight"));
    set(&mut e.preferred_width, f.float("m_PreferredWidth"));
    set(&mut e.preferred_height, f.float("m_PreferredHeight"));
    set(&mut e.flexible_width, f.float("m_FlexibleWidth"));
    set(&mut e.flexible_height, f.float("m_FlexibleHeight"));
    set(&mut e.layout_priority, f.int("m_LayoutPriority"));
    e
}

fn color_block(f: &mut Fields<'_>) -> ColorBlock {
    let mut block = ColorBlock::default();
    set(&mut block.normal_color, f.color("m_NormalColor"));
    set(&mut block.highlighted_color, f.color("m_HighlightedColor"));
    set(&mut block.pressed_color, f.color("m_PressedColor"));
    set(&mut block.selected_color, f.color("m_SelectedColor"));
    set(&mut block.disabled_color, f.color("m_DisabledColor"));
    set(&mut block.color_multiplier, f.float("m_ColorMultiplier"));
    set(&mut block.fade_duration, f.float("m_FadeDuration"));
    block
}

fn selectable(f: &mut Fields<'_>, s: &mut Selectable) {
    set(&mut s.interactable, f.flag("m_Interactable"));
    set(&mut s.transition, f.pick("m_Transition", &[Transition::None, Transition::ColorTint, Transition::SpriteSwap, Transition::Animation]));
    set(&mut s.colors, f.nested("m_Colors", color_block));
    set(&mut s.target_graphic, f.comp("m_TargetGraphic", GRAPHICS));
}

const DIRECTIONS: [Direction; 4] = [Direction::LeftToRight, Direction::RightToLeft, Direction::BottomToTop, Direction::TopToBottom];

fn slider(f: &mut Fields<'_>) -> Slider {
    let mut s = Slider::default();
    selectable(f, &mut s.selectable);
    set(&mut s.fill_rect, f.rect("m_FillRect"));
    set(&mut s.handle_rect, f.rect("m_HandleRect"));
    set(&mut s.direction, f.pick("m_Direction", &DIRECTIONS));
    set(&mut s.min_value, f.float("m_MinValue"));
    set(&mut s.max_value, f.float("m_MaxValue"));
    set(&mut s.whole_numbers, f.flag("m_WholeNumbers"));
    set(&mut s.raw_value, f.float("m_Value"));
    s
}

fn scrollbar(f: &mut Fields<'_>) -> Scrollbar {
    let mut s = Scrollbar::default();
    selectable(f, &mut s.selectable);
    set(&mut s.handle_rect, f.rect("m_HandleRect"));
    set(&mut s.direction, f.pick("m_Direction", &DIRECTIONS));
    set(&mut s.raw_value, f.float("m_Value"));
    set(&mut s.size, f.float("m_Size"));
    set(&mut s.number_of_steps, f.int("m_NumberOfSteps"));
    s
}

fn toggle(f: &mut Fields<'_>) -> Toggle {
    let mut toggle = Toggle::default();
    selectable(f, &mut toggle.selectable);
    set(&mut toggle.group, f.comp("m_Group", &["ToggleGroup"]));
    set(&mut toggle.is_on, f.flag("m_IsOn"));
    set(&mut toggle.fade, f.pick("toggleTransition", &[false, true]));
    set(&mut toggle.graphic, f.comp("graphic", GRAPHICS));
    toggle
}

fn scroll_rect(f: &mut Fields<'_>) -> ScrollRect {
    let visibility = [ScrollbarVisibility::Permanent, ScrollbarVisibility::AutoHide, ScrollbarVisibility::AutoHideAndExpandViewport];
    let mut s = ScrollRect::default();
    set(&mut s.content, f.rect("m_Content"));
    set(&mut s.horizontal, f.flag("m_Horizontal"));
    set(&mut s.vertical, f.flag("m_Vertical"));
    set(&mut s.movement_type, f.pick("m_MovementType", &[MovementType::Unrestricted, MovementType::Elastic, MovementType::Clamped]));
    set(&mut s.elasticity, f.float("m_Elasticity"));
    set(&mut s.inertia, f.flag("m_Inertia"));
    set(&mut s.deceleration_rate, f.float("m_DecelerationRate"));
    set(&mut s.viewport, f.rect("m_Viewport"));
    set(&mut s.scrollbars[0], f.comp("m_HorizontalScrollbar", &["Scrollbar"]));
    set(&mut s.scrollbars[1], f.comp("m_VerticalScrollbar", &["Scrollbar"]));
    set(&mut s.scrollbar_visibility[0], f.pick("m_HorizontalScrollbarVisibility", &visibility));
    set(&mut s.scrollbar_visibility[1], f.pick("m_VerticalScrollbarVisibility", &visibility));
    set(&mut s.scrollbar_spacing[0], f.float("m_HorizontalScrollbarSpacing"));
    set(&mut s.scrollbar_spacing[1], f.float("m_VerticalScrollbarSpacing"));
    s
}

pub fn scaler(f: &mut Fields<'_>) -> CanvasScaler {
    let mut s = CanvasScaler::default();
    set(&mut s.ui_scale_mode, f.pick("m_UiScaleMode", &[ScaleMode::ConstantPixelSize, ScaleMode::ScaleWithScreenSize, ScaleMode::ConstantPhysicalSize]));
    set(&mut s.reference_pixels_per_unit, f.float("m_ReferencePixelsPerUnit"));
    set(&mut s.scale_factor, f.float("m_ScaleFactor"));
    set(&mut s.reference_resolution, f.xy("m_ReferenceResolution"));
    set(&mut s.screen_match_mode, f.pick("m_ScreenMatchMode", &[ScreenMatchMode::MatchWidthOrHeight, ScreenMatchMode::Expand, ScreenMatchMode::Shrink]));
    set(&mut s.match_width_or_height, f.float("m_MatchWidthOrHeight"));
    set(&mut s.physical_unit, f.pick("m_PhysicalUnit", &[Unit::Centimeters, Unit::Millimeters, Unit::Inches, Unit::Points, Unit::Picas]));
    set(&mut s.fallback_screen_dpi, f.float("m_FallbackScreenDPI"));
    set(&mut s.default_sprite_dpi, f.float("m_DefaultSpriteDPI"));
    set(&mut s.dynamic_pixels_per_unit, f.float("m_DynamicPixelsPerUnit"));
    s
}

/// The `Kind` of a UnityEngine.UI or native class; `None` = not one of them.
pub fn kind(class: &str, f: &mut Fields<'_>) -> Option<Kind> {
    Some(match class {
        "Canvas" => Kind::Canvas(Canvas::default()),
        "CanvasGroup" => {
            let mut group = CanvasGroup::default();
            set(&mut group.interactable, f.flag("interactable"));
            set(&mut group.ignore_parent_groups, f.flag("ignoreParentGroups"));
            Kind::CanvasGroup(group)
        }
        "HorizontalLayoutGroup" | "VerticalLayoutGroup" | "GridLayoutGroup" => Kind::Group(group(f, class)),
        "LayoutElement" => Kind::LayoutElement(layout_element(f)),
        "ContentSizeFitter" => {
            let fit = [FitMode::Unconstrained, FitMode::MinSize, FitMode::PreferredSize];
            let mut fitter = ContentSizeFitter::default();
            set(&mut fitter.horizontal_fit, f.pick("m_HorizontalFit", &fit));
            set(&mut fitter.vertical_fit, f.pick("m_VerticalFit", &fit));
            Kind::ContentSizeFitter(fitter)
        }
        "AspectRatioFitter" => {
            use AspectMode::*;
            let mut a = AspectRatioFitter::default();
            set(&mut a.aspect_mode, f.pick("m_AspectMode", &[None, WidthControlsHeight, HeightControlsWidth, FitInParent, EnvelopeParent]));
            set(&mut a.aspect_ratio, f.float("m_AspectRatio"));
            Kind::AspectRatioFitter(a)
        }
        "Slider" => Kind::Slider(slider(f)),
        "Scrollbar" => Kind::Scrollbar(scrollbar(f)),
        "Toggle" => Kind::Toggle(toggle(f)),
        "ToggleGroup" => {
            let mut group = ToggleGroup::default();
            set(&mut group.allow_switch_off, f.flag("m_AllowSwitchOff"));
            Kind::ToggleGroup(group)
        }
        "ScrollRect" => Kind::ScrollRect(scroll_rect(f)),
        "Selectable" | "Button" => {
            let mut s = Selectable::default();
            s.button = class == "Button";
            selectable(f, &mut s);
            Kind::Selectable(s)
        }
        _ => return crate::kinds_graphic::kind(class, f),
    })
}
