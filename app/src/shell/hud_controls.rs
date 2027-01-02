use super::*;

impl AppShell {
    pub(super) fn sync_hud(&mut self, cx: &mut Context<Self>) {
        self.trainer_view.hud_enabled = self.hud_cfg.enabled;
        self.client.set_hud_settings(&self.hud_cfg);
        self.client.set_hud_active(self.hud_cfg.enabled);
        self.refresh_hud(cx);
    }

    pub(super) fn refresh_hud(&mut self, cx: &mut Context<Self>) {
        if self.desktop.allow_close.load(Ordering::Acquire) {
            self.hud.close(cx);
            return;
        }
        let on_lock = make_hud_on_lock(cx.entity().downgrade());
        self.hud.sync(
            &self.hud_cfg,
            self.hud_drag_mode,
            self.last_scale_factor,
            &self.client,
            on_lock,
            cx,
        );
    }

    pub(super) fn finish_hud_drag_mode(&mut self) {
        if let Some(pos) = self.hud.capture_drag_rel_pos() {
            self.hud_cfg.pos_rel = Some(pos);
        }
        self.hud_drag_mode = false;
    }

    pub(super) fn toggle_hud(&mut self, cx: &mut Context<Self>) {
        self.hud_cfg.enabled = !self.hud_cfg.enabled;
        self.client.change_memory(|m| {
            m.set(
                er_protocol::ids::TARGET_HUD,
                self.hud_cfg.enabled as u8 as f32,
            )
        });
        if !self.hud_cfg.enabled && self.hud_drag_mode {
            self.finish_hud_drag_mode();
        }
        self.sync_hud(cx);
        self.persist_config();
        self.client.show_toast(if self.hud_cfg.enabled {
            "敌情面板：已开启"
        } else {
            "敌情面板：已关闭"
        });
        cx.notify();
    }

    pub(super) fn set_hud_drag_mode(&mut self, drag: bool, cx: &mut Context<Self>) {
        if self.hud_drag_mode && !drag {
            self.finish_hud_drag_mode();
            self.sync_hud(cx);
            self.persist_config();
            self.client.show_toast("已锁定敌情面板位置");
        } else if !self.hud_drag_mode && drag {
            self.hud_drag_mode = true;
            self.sync_hud(cx);
        }
        cx.notify();
    }

    pub(super) fn open_hud_cfg_modal(&mut self, cx: &mut Context<Self>) {
        self.modal_seq = self.modal_seq.wrapping_add(1);
        self.modal_return_focus = None;
        self.hud_cfg_scroll_handle
            .set_offset(point(px(0.0), px(0.0)));
        self.show_hud_cfg_modal = true;
        cx.notify();
    }

    pub(super) fn step_hud_layout_field(
        &mut self,
        idx: usize,
        delta: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(spec) = HUD_LAYOUT_FIELDS.get(idx) else {
            return;
        };
        let cur = (spec.get)(&self.hud_cfg.layout);
        let next = (((cur + delta) * 10.0).round() / 10.0).clamp(spec.min, spec.max);
        (spec.set)(&mut self.hud_cfg.layout, next);
        if let Some(inp) = self.hud_layout_inputs.get(idx) {
            let formatted = HudLayout::format_val(next);
            inp.update(cx, |s, cx| s.set_value(formatted, window, cx));
        }
        self.sync_hud(cx);
        self.persist_config();
        cx.notify();
    }

    pub(super) fn reset_hud_layout(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let defaults = HudLayout::default();
        self.hud_cfg.layout = defaults;
        for (idx, spec) in HUD_LAYOUT_FIELDS.iter().enumerate() {
            if let Some(inp) = self.hud_layout_inputs.get(idx) {
                let formatted = HudLayout::format_val((spec.get)(&defaults));
                inp.update(cx, |s, cx| s.set_value(formatted, window, cx));
            }
        }
        self.sync_hud(cx);
        self.persist_config();
        self.client.show_toast("已恢复默认布局参数");
        cx.notify();
    }

    pub(super) fn hud_modal_focus_order(&self) -> Vec<(HudModalTarget, FocusHandle)> {
        let mut order = Vec::with_capacity(64);
        if self.hud_cfg.pos_rel.is_some() {
            order.push((HudModalTarget::ResetPos, self.hud_reset_pos_focus.clone()));
        }
        order.push((
            HudModalTarget::DragToggle,
            self.hud_drag_toggle_focus.clone(),
        ));
        for (index, handle) in self.hud_tab_focus.iter().enumerate() {
            order.push((HudModalTarget::Tab(index), handle.clone()));
        }
        if self.hud_cfg_tab == 0 {
            for (index, handle) in self.hud_opacity_focus.iter().enumerate() {
                order.push((HudModalTarget::Opacity(index), handle.clone()));
            }
            for (index, handle) in self.hud_scale_focus.iter().enumerate() {
                order.push((HudModalTarget::Scale(index), handle.clone()));
            }
            for (index, handle) in self.hud_flag_focus.iter().enumerate() {
                order.push((HudModalTarget::Flag(index), handle.clone()));
            }
        } else {
            order.push((
                HudModalTarget::CopyParams,
                self.hud_copy_params_focus.clone(),
            ));
            order.push((
                HudModalTarget::ResetLayout,
                self.hud_reset_layout_focus.clone(),
            ));
            for index in 0..HUD_LAYOUT_FIELDS.len() {
                order.push((
                    HudModalTarget::Dec(index),
                    self.hud_step_dec_focus[index].clone(),
                ));
                order.push((
                    HudModalTarget::Input(index),
                    self.hud_layout_input_focus[index].clone(),
                ));
                order.push((
                    HudModalTarget::Inc(index),
                    self.hud_step_inc_focus[index].clone(),
                ));
            }
        }
        order.push((HudModalTarget::Done, self.modal_primary_focus.clone()));
        order
    }

    fn hud_modal_anchor_index(target: HudModalTarget) -> Option<usize> {
        match target {
            HudModalTarget::ResetPos | HudModalTarget::DragToggle => Some(HUD_ANCHOR_POS),
            HudModalTarget::Tab(_) => Some(HUD_ANCHOR_TABS),
            HudModalTarget::Opacity(_) => Some(HUD_ANCHOR_OPACITY),
            HudModalTarget::Scale(_) => Some(HUD_ANCHOR_SCALE),
            HudModalTarget::Flag(index) => Some(HUD_ANCHOR_FLAGS + index / 2),
            HudModalTarget::CopyParams | HudModalTarget::ResetLayout => Some(HUD_ANCHOR_ACTIONS),
            HudModalTarget::Dec(index)
            | HudModalTarget::Input(index)
            | HudModalTarget::Inc(index) => Some(HUD_ANCHOR_FIELDS + index / 2),
            HudModalTarget::Done => None,
        }
    }

    pub(super) fn focus_hud_modal_target(
        &self,
        target: HudModalTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let handle = match target {
            HudModalTarget::Tab(index) => self.hud_tab_focus.get(index).cloned(),
            HudModalTarget::ResetPos => Some(self.hud_reset_pos_focus.clone()),
            HudModalTarget::DragToggle => Some(self.hud_drag_toggle_focus.clone()),
            HudModalTarget::Opacity(index) => self.hud_opacity_focus.get(index).cloned(),
            HudModalTarget::Scale(index) => self.hud_scale_focus.get(index).cloned(),
            HudModalTarget::Flag(index) => self.hud_flag_focus.get(index).cloned(),
            HudModalTarget::CopyParams => Some(self.hud_copy_params_focus.clone()),
            HudModalTarget::ResetLayout => Some(self.hud_reset_layout_focus.clone()),
            HudModalTarget::Dec(index) => self.hud_step_dec_focus.get(index).cloned(),
            HudModalTarget::Input(index) => self.hud_layout_input_focus.get(index).cloned(),
            HudModalTarget::Inc(index) => self.hud_step_inc_focus.get(index).cloned(),
            HudModalTarget::Done => Some(self.modal_primary_focus.clone()),
        };
        if let Some(handle) = handle {
            if let Some(anchor_index) = Self::hud_modal_anchor_index(target)
                && let Some(anchor) = self.hud_modal_anchors.get(anchor_index)
            {
                anchor.scroll_to(window, cx);
                let scroll_handle = self.hud_cfg_scroll_handle.clone();
                window.on_next_frame(move |_, cx| {
                    let y = scroll_handle.offset().y;
                    scroll_handle.set_offset(point(px(0.0), y));
                    cx.refresh_windows();
                });
            }
            window.focus(&handle, cx);
        }
    }

    fn toggle_hud_flag(&mut self, index: usize, cx: &mut Context<Self>) {
        match index {
            0 => self.hud_cfg.show_hp = !self.hud_cfg.show_hp,
            1 => self.hud_cfg.show_fp = !self.hud_cfg.show_fp,
            2 => self.hud_cfg.show_stamina = !self.hud_cfg.show_stamina,
            3 => self.hud_cfg.show_stagger = !self.hud_cfg.show_stagger,
            4 => self.hud_cfg.show_stagger_timer = !self.hud_cfg.show_stagger_timer,
            5 => self.hud_cfg.hide_bar_text = !self.hud_cfg.hide_bar_text,
            6 => self.hud_cfg.show_dmg_grid = !self.hud_cfg.show_dmg_grid,
            7 => self.hud_cfg.use_dynamic_mults = !self.hud_cfg.use_dynamic_mults,
            8 => self.hud_cfg.show_best_effects = !self.hud_cfg.show_best_effects,
            9 => self.hud_cfg.show_immune_effects = !self.hud_cfg.show_immune_effects,
            10 => self.hud_cfg.show_effect_bars = !self.hud_cfg.show_effect_bars,
            11 => self.hud_cfg.hide_blight_madness = !self.hud_cfg.hide_blight_madness,
            _ => return,
        }
        self.sync_hud(cx);
        self.persist_config();
        cx.notify();
    }

    pub(super) fn activate_hud_modal_target(
        &mut self,
        target: HudModalTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match target {
            HudModalTarget::Tab(index) => {
                self.hud_cfg_tab = index.min(1) as u8;
            }
            HudModalTarget::ResetPos => {
                self.hud_cfg.pos_rel = None;
                self.sync_hud(cx);
                self.persist_config();
                self.client.show_toast("已重置敌情面板到右上角");
                window.focus(&self.hud_drag_toggle_focus, cx);
            }
            HudModalTarget::DragToggle => {
                self.set_hud_drag_mode(!self.hud_drag_mode, cx);
            }
            HudModalTarget::Opacity(index) => {
                if let Some(value) = HUD_OPACITY_VALUES.get(index).copied() {
                    self.hud_cfg.opacity = value;
                    self.sync_hud(cx);
                    self.persist_config();
                }
            }
            HudModalTarget::Scale(index) => {
                if let Some(value) = HUD_SCALE_VALUES.get(index).copied() {
                    self.hud_cfg.scale = value;
                    self.sync_hud(cx);
                    self.persist_config();
                }
            }
            HudModalTarget::Flag(index) => self.toggle_hud_flag(index, cx),
            HudModalTarget::CopyParams => {
                let summary = self
                    .hud_cfg
                    .layout
                    .summary_text(self.hud_cfg.scale, self.hud_cfg.opacity);
                cx.write_to_clipboard(ClipboardItem::new_string(summary));
                self.client.show_toast("已复制当前参数到剪贴板");
            }
            HudModalTarget::ResetLayout => self.reset_hud_layout(window, cx),
            HudModalTarget::Dec(index) => {
                if let Some(spec) = HUD_LAYOUT_FIELDS.get(index) {
                    self.step_hud_layout_field(index, -spec.step, window, cx);
                }
            }
            HudModalTarget::Input(_) => {}
            HudModalTarget::Inc(index) => {
                if let Some(spec) = HUD_LAYOUT_FIELDS.get(index) {
                    self.step_hud_layout_field(index, spec.step, window, cx);
                }
            }
            HudModalTarget::Done => {
                if self.hud_drag_mode {
                    self.set_hud_drag_mode(false, cx);
                }
                self.show_hud_cfg_modal = false;
            }
        }
        cx.notify();
    }
}
