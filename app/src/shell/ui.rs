mod buttons;
mod cards;
mod segments;
mod theme;

pub use buttons::*;
pub use cards::*;
pub use segments::*;
pub use theme::*;

use er_protocol::{ActionCommand, BlockWarpTarget, FeatureId, ids};
use gpui_kit::assets::IconName;
use gpui_kit::component::Icon;
use gpui_kit::component::input::InputState;
use gpui_kit::component::theme::ActiveTheme;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::*;
use gracevault_model::ToastTone;

use crate::ipc::{ClientSnapshot, TrainerClient};

pub mod type_scale {
    pub const DIALOG: f32 = 15.;
    pub const SECTION: f32 = 16.;
    pub const BODY: f32 = 14.;
    pub const CONTROL: f32 = 13.;
    pub const META: f32 = 12.;
}

pub const MAX_VISIBLE_ROWS: usize = 120;

/// Attach to the input frame, including any suffix or clear button. Capture
/// runs before the destination handles the press, so it can still take focus.
pub fn blur_input_on_outside_press(
    input: &Entity<InputState>,
) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) + use<> {
    let input = input.clone();
    move |_event, window, cx| {
        let state = input.read(cx);
        if state.has_selection_focus(window, cx)
            || state.focus_handle(cx).contains_focused(window, cx)
        {
            window.blur(cx);
        }
    }
}

pub fn icon(name: IconName, size_px: f32, color: Hsla) -> impl IntoElement {
    Icon::new(name).size(px(size_px)).text_color(color)
}

/// Unified empty / no-result surface (ST-01): centered icon, title and optional hint.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum StateTone {
    Neutral,
    Loading,
    Error,
}

/// Centered state message shared by area empty/loading/error placeholders.
/// Neutral uses the muted text hierarchy; loading and error add an icon tone
/// while keeping title/hint typography and spacing identical.
pub fn state_message(
    icon_name: IconName,
    title: impl Into<SharedString>,
    hint: Option<&'static str>,
    tone: StateTone,
    p: Palette,
) -> impl IntoElement {
    let title = title.into();
    let icon_color = match tone {
        StateTone::Neutral => p.muted,
        StateTone::Loading => p.accent_ink,
        StateTone::Error => p.red,
    };
    let title_color = match tone {
        StateTone::Neutral => p.text_secondary,
        StateTone::Loading | StateTone::Error => p.text,
    };
    let mut root = div()
        .w_full()
        .py(px(36.0))
        .px_4()
        .flex()
        .flex_col()
        .items_center()
        .gap_2()
        .child(icon(icon_name, 22.0, icon_color))
        .child(
            div()
                .text_size(px(type_scale::BODY))
                .font_weight(FontWeight::NORMAL)
                .text_color(title_color)
                .child(title),
        );
    if let Some(hint) = hint {
        root = root.child(
            div()
                .text_size(px(type_scale::META))
                .font_weight(FontWeight::NORMAL)
                .text_color(p.muted)
                .text_center()
                .child(hint),
        );
    }
    root
}

pub fn empty_state(
    icon_name: IconName,
    title: impl Into<SharedString>,
    hint: Option<&'static str>,
    p: Palette,
) -> impl IntoElement {
    state_message(icon_name, title, hint, StateTone::Neutral, p)
}

/// Shared surface for anchored menus and compact popovers: 8px radius,
/// popover fill, strong border, 6px inset and 2px item rhythm.
pub fn menu_surface(p: Palette) -> Div {
    div()
        .p(px(6.0))
        .gap(px(2.0))
        .rounded_lg()
        .bg(p.popover)
        .border_1()
        .border_color(p.border_strong)
        .shadow_md()
}

pub fn is_valid_pos(pos: [f32; 3]) -> bool {
    pos.iter().all(|v| v.is_finite())
        && !(pos[0].abs() < 0.001 && pos[1].abs() < 0.001 && pos[2].abs() < 0.001)
}

fn style_tooltip(tooltip: Tooltip, p: Palette) -> Tooltip {
    tooltip
        .bg(p.popover)
        .text_color(p.text)
        .border_1()
        .border_color(p.border)
        .rounded(px(6.0))
        .shadow_md()
        .px(px(8.0))
        .py(px(5.0))
        .text_size(px(type_scale::META))
        .font_weight(FontWeight::NORMAL)
}

pub fn simple_tooltip(text: impl Into<SharedString>, window: &mut Window, cx: &mut App) -> AnyView {
    let p = Palette::from_theme(cx.theme());
    style_tooltip(Tooltip::new(text.into()), p).build(window, cx)
}

/// Keyboard-focus mirror of the two Trainer top-bar action tooltips. Hover
/// tooltips keep their existing 500 ms delay; focus uses the same text and
/// styling immediately, and skips a disabled reset action.
pub fn topbar_focus_tooltip(
    trainer_actions_visible: bool,
    active_count: usize,
    filter_focused: bool,
    filter_hovered: bool,
    reset_focused: bool,
    reset_hovered: bool,
) -> Option<&'static str> {
    if !trainer_actions_visible {
        return None;
    }
    if reset_focused && !reset_hovered && active_count > 0 {
        return Some("还原全部临时修改，保留存档和设置");
    }
    if filter_focused && !filter_hovered {
        return Some("仅看已开启");
    }
    None
}

/// Keyboard-focus mirror for the sidebar settings gear. Hover keeps the
/// native 500 ms tooltip; keyboard focus shows the same text immediately.
pub fn sidebar_focus_tooltip(
    settings_focused: bool,
    settings_hovered: bool,
) -> Option<&'static str> {
    (settings_focused && !settings_hovered).then_some("设置")
}

pub fn two_line_tooltip(
    line1: String,
    line2: String,
    window: &mut Window,
    cx: &mut App,
) -> AnyView {
    let p = Palette::from_theme(cx.theme());
    style_tooltip(
        Tooltip::element(move |_, cx| {
            let p = Palette::from_theme(cx.theme());
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .text_size(px(type_scale::META))
                        .font_weight(FontWeight::NORMAL)
                        .text_color(p.text)
                        .child(line1.clone()),
                )
                .child(
                    div()
                        .text_size(px(type_scale::META))
                        .font_weight(FontWeight::NORMAL)
                        .text_color(p.text_secondary)
                        .child(line2.clone()),
                )
        }),
        p,
    )
    .build(window, cx)
}

pub fn kbd_badge(label: impl Into<SharedString>, p: Palette) -> impl IntoElement {
    div()
        .flex_shrink_0()
        .whitespace_nowrap()
        .h(px(20.0))
        .flex()
        .items_center()
        .px(px(5.0))
        .rounded(px(4.0))
        .border_1()
        .border_color(p.border)
        .text_size(px(type_scale::META))
        .text_color(p.muted)
        .child(label.into())
}

pub fn unavailable_badge(label: &'static str, p: Palette) -> impl IntoElement {
    div()
        .flex_shrink_0()
        .px(px(4.0))
        .py(px(0.5))
        .rounded_sm()
        .bg(p.amber_soft)
        .border_1()
        .border_color(p.amber_border)
        .text_size(px(type_scale::CONTROL))
        .text_color(p.amber)
        .child(label)
}

pub fn toast_tone_icon(p: Palette, tone: ToastTone) -> (IconName, Hsla) {
    match tone {
        ToastTone::Error => (IconName::CircleAlert, p.red),
        ToastTone::Info => (IconName::Info, p.accent_ink),
        ToastTone::Success => (IconName::Check, p.green),
    }
}

pub fn toast_surface(p: Palette, tone: ToastTone) -> Div {
    let (border, bg) = match tone {
        ToastTone::Error => (p.danger_border, p.danger_soft),
        ToastTone::Info | ToastTone::Success => (p.border, p.popover),
    };
    div()
        .max_w_full()
        .flex()
        .items_center()
        .gap_2()
        .px_3()
        .rounded_lg()
        .border_1()
        .border_color(border)
        .shadow_md()
        .bg(bg)
        .occlude()
        .text_color(p.text)
        .text_size(px(type_scale::CONTROL))
}

/// Standard 28×28 neutral icon-only button: transparent surface, 6px radius,
/// 14px muted icon, hover surface and pointer cursor. Callers attach their own
/// id, tooltip and click/focus behaviour; compact mini/toast variants stay
/// denser by design.
pub fn icon_button(id: impl Into<ElementId>, icon_name: IconName, p: Palette) -> Stateful<Div> {
    div()
        .id(id)
        .flex_shrink_0()
        .size(px(28.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(6.0))
        .cursor_pointer()
        .hover(move |s| s.bg(p.surface_hover))
        .child(icon(icon_name, 14.0, p.muted))
}

pub fn dismiss_icon_btn(
    id: impl Into<ElementId>,
    icon_size: f32,
    color: Hsla,
    p: Palette,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .p(px(3.0))
        .rounded_sm()
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .hover(move |s| s.bg(p.surface_hover))
        .tooltip(move |w, cx| simple_tooltip("关闭", w, cx))
        .on_click(move |_, window, cx| {
            on_click(window, cx);
            cx.refresh_windows();
        })
        .child(icon(IconName::X, icon_size, color))
}

pub fn notice_bar(
    dismiss_id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    p: Palette,
    on_dismiss: impl Fn(&mut Window, &mut App) + 'static,
) -> Div {
    let text = text.into();
    div()
        .px_3()
        .py_2()
        .rounded_md()
        .bg(p.danger_soft)
        .border_1()
        .border_color(p.danger_border)
        .flex()
        .items_center()
        .gap_2()
        .text_size(px(type_scale::META))
        .text_color(p.red)
        .child(icon(IconName::CircleAlert, 14.0, p.red))
        .child(div().flex_1().min_w_0().truncate().child(text))
        .child(dismiss_icon_btn(dismiss_id, 12.0, p.red, p, on_dismiss))
}

pub fn feature_help(id: FeatureId) -> &'static str {
    match id {
        ids::GOD_MODE => "免受敌人攻击造成的伤害。",
        ids::INF_HP => "维持角色生命值。",
        ids::NO_FALL_DAMAGE => {
            "免疫从高处落地造成的伤害和死亡，骑乘灵马时同样生效。掉入深渊或触发地图死亡区域仍会死亡。"
        }
        ids::INF_FP => "施放魔法和战技时维持专注值。",
        ids::INF_STAMINA => "攻击、翻滚和冲刺时维持精力。",
        ids::INF_GOODS => "使用消耗品时保留数量。",
        ids::INF_ARROWS => "射击时保留箭矢和弩箭。",
        ids::ONE_HIT_KILL => "大幅提高攻击对敌人造成的伤害。",
        ids::HORSE_NO_DEAD => "骑乘时保护灵马。",
        ids::IMMUNE_STATUS => "防止异常状态累积。",
        ids::STEALTH_MODE => "降低敌人发现你的几率。",
        ids::NO_RUNE_LOSS => "角色死亡时保留携带的卢恩。",
        ids::DISABLE_ENEMY_AI => "暂停敌人的自主行动。",
        ids::PARRY_ASSIST => "显示弹反时机，点击齿轮调整提示。",
        ids::FULL_FRAME_PARRY => "延长弹反动作的有效判定时间。",
        ids::TARGET_HUD => "显示目标信息，点击齿轮调整面板。",
        ids::AUTO_PICKUP => "自动收取范围内符合下方筛选的物品。",
        ids::AUTO_PICKUP_SKIP_MINE_STONES => "自动拾取时略过矿洞中的锻造石。",
        ids::INFINITE_GREAT_RUNE => "维持已装备大卢恩的效果。",
        ids::SENTRY_TORCH_REVEAL => "获得哨兵火把识破隐身敌人的效果。",
        ids::FREEZE_TIME => "暂停游戏内的昼夜变化。",
        ids::FORCE_FAST_TRAVEL => "解除快速传送的场景限制。",
        ids::SHOW_ALL_MAPS => "临时显示完整地图，关闭后恢复。",
        ids::SHOW_ALL_GRACES => "临时开放赐福，关闭后恢复。",
        ids::OUTGOING_DAMAGE_MULT => "调整对敌人造成的伤害，1x 为原始伤害。",
        ids::INCOMING_DAMAGE_MULT => "调整承受的伤害，0x 为零伤害。",
        ids::PLAYER_SPEED => "调整角色动作速度，1x 为正常速度。",
        ids::LIGHT_MODE => "选择跟随角色的照明效果。",
        ids::BUFF_DURATION_MULT => "调整武器附魔的持续时间。",
        _ => "调整当前游戏设置。",
    }
}

/// Shared section heading used by the settings page tabs.
pub fn count_active_mods(snap: &ClientSnapshot) -> usize {
    crate::trainer_memory::PAGES
        .into_iter()
        .map(|p| snap.count(p))
        .sum()
}

pub fn warp_to_saved_slot(client: &TrainerClient, slot: ([f32; 3], i32), slot_idx: usize) {
    let (sp, saved_block) = slot;
    let toast = format!("已请求传送至槽 {}", slot_idx + 1);
    // Delegate distance & overworld-grid delta check to agent using live BlockPosition.
    if saved_block != 0 {
        client.run_action_with_toast(
            ActionCommand::WarpBlock(BlockWarpTarget {
                block_id: saved_block as u32,
                pos: sp,
                angle: 0.0,
            }),
            toast,
        );
    } else {
        client.run_action_with_toast(ActionCommand::WarpCoords { pos: sp }, toast);
    }
}

#[allow(clippy::too_many_arguments)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ModalSize {
    Compact,
    Standard,
    Large,
}

impl ModalSize {
    pub fn width(self) -> f32 {
        match self {
            ModalSize::Compact => 400.0,
            ModalSize::Standard => 560.0,
            ModalSize::Large => 744.0,
        }
    }
}

/// Shared dialog footer: fixed 52px surface, bottom inner corners, right-aligned
/// action row. Callers add `.justify_end()` / `.justify_between()` and the
/// `dialog_btn` children so every modal footer uses the same metrics.
pub fn modal_footer(p: Palette) -> Div {
    div()
        .flex_shrink_0()
        .h(px(52.0))
        .px(px(16.0))
        .bg(p.sidebar)
        .rounded_bl(px(7.0))
        .rounded_br(px(7.0))
        .border_t_1()
        .border_color(p.border)
        .flex()
        .items_center()
        .gap(px(8.0))
}

pub struct ModalSpec {
    id_prefix: &'static str,
    size: ModalSize,
    header_icon: IconName,
    title: SharedString,
}

impl ModalSpec {
    pub fn new(
        id_prefix: &'static str,
        size: ModalSize,
        header_icon: IconName,
        title: impl Into<SharedString>,
    ) -> Self {
        Self {
            id_prefix,
            size,
            header_icon,
            title: title.into(),
        }
    }
}

pub fn modal_card_backdrop(
    spec: ModalSpec,
    body: impl IntoElement,
    anim_seq: Option<u64>,
    p: Palette,
    on_close: impl Fn(&mut App) + 'static,
) -> impl IntoElement {
    let ModalSpec {
        id_prefix,
        size,
        header_icon,
        title,
    } = spec;
    let on_close_x = std::rc::Rc::new(on_close);
    let on_close_bg = std::rc::Rc::clone(&on_close_x);
    let card = div()
        .id((id_prefix, 1usize))
        .w(px(size.width()))
        .max_w(relative(0.92))
        .max_h(relative(0.88))
        .rounded(px(8.0))
        .bg(p.popover)
        .border_1()
        .border_color(p.border)
        .flex()
        .flex_col()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            div()
                .flex_shrink_0()
                .h(px(52.0))
                .px(px(14.0))
                .bg(p.sidebar)
                .rounded_tl(px(7.0))
                .rounded_tr(px(7.0))
                .border_b_1()
                .border_color(p.border)
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(icon(header_icon, 16.0, p.text_secondary))
                        .child(
                            div()
                                .text_size(px(type_scale::DIALOG))
                                .font_weight(FontWeight::NORMAL)
                                .text_color(p.text)
                                .child(title),
                        ),
                )
                .child(
                    icon_button((id_prefix, 2usize), IconName::X, p)
                        .tooltip(|w, cx| simple_tooltip("关闭", w, cx))
                        .on_click(move |_, _, cx| {
                            on_close_x(cx);
                        }),
                ),
        )
        .child(
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .rounded_bl(px(7.0))
                .rounded_br(px(7.0))
                .child(body),
        );

    let card_el: AnyElement = if let Some(seq) = anim_seq
        && crate::win32::animations_enabled()
    {
        card.with_animation(
            (id_prefix, seq),
            Animation::new(std::time::Duration::from_millis(140)).with_easing(ease_out_quint()),
            |el, delta| el.opacity(0.6 + 0.4 * delta),
        )
        .into_any_element()
    } else {
        card.into_any_element()
    };

    div()
        .id((id_prefix, 0usize))
        .absolute()
        .inset_0()
        .occlude()
        .bg(p.backdrop)
        .flex()
        .items_center()
        .justify_center()
        .on_mouse_down(MouseButton::Left, move |_, _, cx| {
            on_close_bg(cx);
        })
        .child(card_el)
}

#[cfg(test)]
mod tests {
    fn rel_lum(hex: u32) -> f64 {
        let lin = |c: u32| {
            let s = c as f64 / 255.0;
            if s <= 0.03928 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * lin((hex >> 16) & 0xff)
            + 0.7152 * lin((hex >> 8) & 0xff)
            + 0.0722 * lin(hex & 0xff)
    }

    fn contrast(fg: u32, bg: u32) -> f64 {
        let (l1, l2) = (rel_lum(fg), rel_lum(bg));
        (l1.max(l2) + 0.05) / (l1.min(l2) + 0.05)
    }

    #[test]
    fn precision_workbench_dark_and_light_meet_wcag_aa() {
        // Dark: Warm Charcoal + Antique Gold
        assert!(contrast(0xeee8dd, 0x12110f) >= 4.5);
        assert!(contrast(0xeee8dd, 0x1a1815) >= 4.5);
        assert!(contrast(0xb8b0a2, 0x1a1815) >= 4.5);
        assert!(contrast(0x8c8375, 0x12110f) >= 4.5);
        assert!(contrast(0x1a1308, 0xc9a15a) >= 4.5);
        assert!(contrast(0xc9a15a, 0x1a1815) >= 4.5);

        // Light: Warm Paper + Antique Gold
        assert!(contrast(0x2a241a, 0xf4eee2) >= 4.5);
        assert!(contrast(0x2a241a, 0xfcf8f0) >= 4.5);
        assert!(contrast(0x544a3a, 0xfcf8f0) >= 4.5);
        assert!(contrast(0x695d4c, 0xf4eee2) >= 4.5);
        assert!(contrast(0x211604, 0xd4a65c) >= 4.5);
        assert!(contrast(0x8f6420, 0xfcf8f0) >= 4.5);
    }

    #[test]
    fn count_active_mods_reflects_connected_state_and_pickup_gating() {
        use super::{ClientSnapshot, count_active_mods};
        use er_protocol::{TelemetrySnapshot, ids, pickup_mask};

        let mut snap = ClientSnapshot {
            connected: false,
            telemetry: TelemetrySnapshot {
                in_world: false,
                active_toggles: vec![ids::GOD_MODE],
                ..Default::default()
            },
            ..Default::default()
        };
        assert_eq!(count_active_mods(&snap), 0);

        snap.connected = true;
        snap.telemetry.in_world = true;
        snap.telemetry.session_id = 1;
        snap.telemetry.auto_pickup_range = 5.0;
        snap.telemetry.auto_pickup_mask = pickup_mask::ALL;
        assert_eq!(count_active_mods(&snap), 1);

        snap.telemetry.active_toggles.push(ids::AUTO_PICKUP);
        snap.telemetry.light_mode = 2;
        assert_eq!(count_active_mods(&snap), 3);

        snap.telemetry.active_toggles.push(ids::INFINITE_GREAT_RUNE);
        assert_eq!(count_active_mods(&snap), 4);
    }

    #[test]
    fn is_valid_pos_rejects_zero_and_non_finite() {
        use super::is_valid_pos;
        assert!(!is_valid_pos([0.0, 0.0, 0.0]));
        assert!(!is_valid_pos([f32::NAN, 1.0, 2.0]));
        assert!(!is_valid_pos([1.0, f32::INFINITY, 2.0]));
        assert!(is_valid_pos([10.0, 20.0, 30.0]));
    }

    #[test]
    fn topbar_focus_tooltip_prioritizes_focused_action_and_hides_disabled_reset() {
        use super::topbar_focus_tooltip;
        assert_eq!(
            topbar_focus_tooltip(false, 3, true, false, true, false),
            None
        );
        assert_eq!(
            topbar_focus_tooltip(true, 0, false, false, true, false),
            None
        );
        assert_eq!(
            topbar_focus_tooltip(true, 3, true, false, false, false),
            Some("仅看已开启")
        );
        assert_eq!(
            topbar_focus_tooltip(true, 3, false, false, true, false),
            Some("还原全部临时修改，保留存档和设置")
        );
        assert_eq!(
            topbar_focus_tooltip(true, 3, false, false, false, false),
            None
        );
        assert_eq!(
            topbar_focus_tooltip(true, 3, true, true, false, false),
            None
        );
        assert_eq!(
            topbar_focus_tooltip(true, 3, false, false, true, true),
            None
        );
        assert_eq!(
            topbar_focus_tooltip(true, 3, true, true, true, false),
            Some("还原全部临时修改，保留存档和设置")
        );
    }

    #[test]
    fn sidebar_focus_tooltip_mirrors_settings_gear_only_when_focused() {
        use super::sidebar_focus_tooltip;
        assert_eq!(sidebar_focus_tooltip(false, false), None);
        assert_eq!(sidebar_focus_tooltip(false, true), None);
        assert_eq!(sidebar_focus_tooltip(true, false), Some("设置"));
        assert_eq!(sidebar_focus_tooltip(true, true), None);
    }

    #[test]
    fn modal_card_backdrop_uses_inner_corner_radii_without_outer_overflow_hidden() {
        let src = include_str!("ui.rs");
        let start = src
            .find("pub fn modal_card_backdrop")
            .expect("modal_card_backdrop missing");
        let body = &src[start..src.find("#[cfg(test)]").unwrap()];
        let header_slice = &body[..body.find("on_close_x(cx)").unwrap()];
        assert!(
            header_slice.contains("rounded_tl(px(7.0))")
                && header_slice.contains("rounded_tr(px(7.0))"),
            "modal header must carry 7px top inner radii to prevent corner bleed"
        );
        assert!(
            !header_slice.contains(".overflow_hidden()"),
            "outer rounded modal card must not rely on rectangular overflow_hidden()"
        );
        assert!(
            body.contains("rounded_bl(px(7.0))") && body.contains("rounded_br(px(7.0))"),
            "modal body wrapper must carry 7px bottom inner radii"
        );
    }

    #[test]
    fn disabled_controls_collapse_to_muted_palette_tokens() {
        use super::{ControlColors, Palette, control_colors};
        use gpui_kit::component::theme::Theme;

        let p = Palette::from_theme(&Theme::default());
        let enabled = ControlColors {
            fg: p.text,
            icon: p.text_secondary,
            bg: p.surface,
            border: p.border_strong,
        };
        assert!(control_colors(true, p, enabled) == enabled);

        let disabled = control_colors(false, p, enabled);
        assert!(disabled.fg == p.muted);
        assert!(disabled.icon == p.muted);
        assert!(disabled.bg == p.bg);
        assert!(disabled.border == p.border);
    }

    #[test]
    fn icon_button_and_checkbox_mark_are_shared_primitives() {
        let ui = include_str!("ui.rs");
        let modals = include_str!("modals.rs");
        let saves = include_str!("modals_saves.rs");
        assert!(ui.contains("pub fn icon_button("));
        assert!(include_str!("ui/buttons.rs").contains("pub fn checkbox_mark("));
        assert_eq!(modals.matches("checkbox_mark(checked, p)").count(), 1);
        assert_eq!(saves.matches("checkbox_mark(remember, p)").count(), 1);
        assert_eq!(
            modals
                .matches("icon_button(\"settings-page-close\", IconName::X, p)")
                .count(),
            1
        );
        assert!(ui.contains("icon_button((id_prefix, 2usize), IconName::X, p)"));
    }

    #[test]
    fn toast_overlays_block_underlay_pointer_events() {
        let ui = include_str!("ui.rs");
        let toast_start = ui
            .find("pub fn toast_surface")
            .expect("toast_surface missing");
        let toast_end = ui.find("pub fn icon_button").expect("icon_button missing");
        let toast = &ui[toast_start..toast_end];
        assert!(
            toast.contains(".occlude()"),
            "toast body must occlude the underlay"
        );

        let dismiss_start = ui
            .find("pub fn dismiss_icon_btn")
            .expect("dismiss_icon_btn missing");
        let dismiss_end = ui.find("pub fn notice_bar").expect("notice_bar missing");
        let dismiss = &ui[dismiss_start..dismiss_end];
        assert!(
            dismiss.contains(".occlude()"),
            "toast close button must occlude the underlay"
        );
        assert!(
            dismiss.contains(".on_mouse_down(MouseButton::Left"),
            "toast close button must stop mouse-down propagation"
        );

        let feedback = include_str!("feedback.rs");
        assert_eq!(feedback.matches(".occlude()").count(), 1);
        assert_eq!(
            feedback.matches(".on_mouse_down(MouseButton::Left").count(),
            1
        );
    }
}
