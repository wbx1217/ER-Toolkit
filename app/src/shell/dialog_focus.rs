use super::*;

impl AppShell {
    pub(super) fn config_open(&self) -> bool {
        self.show_launch_modal
            || self.show_mini_cfg_modal
            || self.show_parry_cfg_modal
            || self.show_hud_cfg_modal
            || self.pending_night_boss.is_some()
    }
    pub(super) fn sync_modal_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let shell_modal_open = self.config_open();
        let saves_modal_open = self.saves.empty_bin.is_some()
            || (self.active_module == ModuleId::SaveVault
                && self.saves.save_model.as_ref().is_some_and(|m| {
                    m.state.purge_confirm.is_some()
                        || m.state.export_confirm.is_some()
                        || m.state.journal.is_some()
                        || m.state.lightbox.is_some()
                }));
        let focus_modal_open = shell_modal_open || saves_modal_open;
        if focus_modal_open && !self.modal_was_open {
            window.focus(&self.modal_primary_focus, cx);
        }
        if !focus_modal_open
            && self.modal_was_open
            && let Some(return_focus) = self.modal_return_focus.take()
        {
            window.focus(&return_focus, cx);
        }
        self.modal_was_open = focus_modal_open;
        let close_confirm_open = self.desktop.show_close_confirm_modal;
        if !close_confirm_open
            && self.close_confirm_was_open
            && let Some(return_focus) = self.close_confirm_return_focus.take()
        {
            window.focus(&return_focus, cx);
        }
        self.close_confirm_was_open = close_confirm_open;
        if self.show_settings_modal && !focus_modal_open && !self.settings_focus_ready {
            let index = self.settings_tab_index();
            window.focus(&self.settings_nav_focus[index], cx);
            self.settings_focus_ready = true;
        }
        if !self.show_settings_modal && self.settings_return_to_gear {
            window.focus(&self.settings_gear_focus, cx);
            self.settings_return_to_gear = false;
        }
    }

    pub(super) fn open_mini_cfg_modal(&mut self, cx: &mut Context<Self>) {
        self.modal_seq = self.modal_seq.wrapping_add(1);
        self.modal_return_focus = None;
        self.show_mini_cfg_modal = true;
        cx.notify();
    }

    pub(super) fn open_launch_modal(&mut self, cx: &mut Context<Self>) {
        self.modal_seq = self.modal_seq.wrapping_add(1);
        self.modal_return_focus = None;
        self.show_launch_modal = true;
        cx.notify();
    }

    pub(super) fn launch_modal_focus_order(&self) -> Vec<(LaunchModalTarget, FocusHandle)> {
        let mut order = Vec::with_capacity(5);
        for (index, handle) in self.launch_mode_focus.iter().enumerate() {
            order.push((LaunchModalTarget::Mode(index), handle.clone()));
        }
        order.push((LaunchModalTarget::Pick, self.launch_pick_focus.clone()));
        order.push((LaunchModalTarget::Done, self.modal_primary_focus.clone()));
        order
    }

    pub(super) fn focus_launch_modal_target(
        &self,
        target: LaunchModalTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let handle = match target {
            LaunchModalTarget::Mode(index) => self.launch_mode_focus.get(index).cloned(),
            LaunchModalTarget::Pick => Some(self.launch_pick_focus.clone()),
            LaunchModalTarget::Done => Some(self.modal_primary_focus.clone()),
        };
        if let Some(handle) = handle {
            window.focus(&handle, cx);
        }
    }

    pub(super) fn select_launch_mode(&mut self, mode: LaunchMode, cx: &mut Context<Self>) {
        self.launch_mode = mode;
        self.persist_config();
        cx.notify();
    }

    pub(super) fn parry_modal_focus_order(&self) -> Vec<(ParryModalTarget, FocusHandle)> {
        let ready = !self.snap.ready() || self.snap.is_feature_available(ids::PARRY_DISPLAY);
        let mut order = Vec::with_capacity(10);
        if ready {
            for (index, handle) in self.parry_mode_focus.iter().enumerate() {
                order.push((ParryModalTarget::Mode(index), handle.clone()));
            }
            for (index, handle) in self.parry_bit_focus.iter().enumerate() {
                order.push((ParryModalTarget::Bit(index), handle.clone()));
            }
        }
        order.push((ParryModalTarget::Records, self.parry_records_focus.clone()));
        order.push((ParryModalTarget::Done, self.modal_primary_focus.clone()));
        order
    }

    pub(super) fn focus_parry_modal_target(
        &self,
        target: ParryModalTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let handle = match target {
            ParryModalTarget::Mode(index) => self.parry_mode_focus.get(index).cloned(),
            ParryModalTarget::Bit(index) => self.parry_bit_focus.get(index).cloned(),
            ParryModalTarget::Records => Some(self.parry_records_focus.clone()),
            ParryModalTarget::Done => Some(self.modal_primary_focus.clone()),
        };
        if let Some(handle) = handle {
            window.focus(&handle, cx);
        }
    }

    pub(super) fn set_parry_preset(&mut self, value: u8, cx: &mut Context<Self>) {
        self.client.set_int(ids::PARRY_DISPLAY, i64::from(value));
        cx.notify();
    }

    pub(super) fn toggle_parry_display_bit(&mut self, bit: u8, cx: &mut Context<Self>) {
        self.client.toggle_parry_bit(bit);
        cx.notify();
    }

    pub(super) fn parry_bit_flag(index: usize) -> Option<u8> {
        PARRY_BIT_FLAGS.get(index).copied()
    }

    pub(super) fn open_parry_records(&self) {
        let path = std::env::temp_dir().join("er_parry.csv");
        let mut cmd = std::process::Command::new("explorer.exe");
        if path.is_file() {
            cmd.arg("/select,").arg(path);
        } else {
            self.client
                .show_info_toast("暂无记录，请先开启分析并进行弹反");
            return;
        }
        if let Err(err) = cmd.spawn() {
            self.client.show_error_toast(format!("打开记录失败：{err}"));
        }
    }

    pub(super) fn mini_config_focus_order(&self) -> Vec<(MiniConfigTarget, FocusHandle)> {
        let mut order = Vec::with_capacity(self.mini_item_focus.len() + 7);
        for (index, handle) in self.mini_preset_focus.iter().enumerate() {
            order.push((MiniConfigTarget::Preset(index), handle.clone()));
        }
        for (index, handle) in self.mini_item_focus.iter().enumerate() {
            order.push((MiniConfigTarget::Item(index), handle.clone()));
        }
        for (index, handle) in self.mini_bar_focus.iter().enumerate() {
            order.push((MiniConfigTarget::Bar(index), handle.clone()));
        }
        order.push((MiniConfigTarget::Done, self.modal_primary_focus.clone()));
        order
    }

    pub(super) fn focus_mini_config_target(
        &self,
        target: MiniConfigTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let handle = match target {
            MiniConfigTarget::Preset(index) => self.mini_preset_focus.get(index).cloned(),
            MiniConfigTarget::Item(index) => self.mini_item_focus.get(index).cloned(),
            MiniConfigTarget::Bar(index) => self.mini_bar_focus.get(index).cloned(),
            MiniConfigTarget::Done => Some(self.modal_primary_focus.clone()),
        };
        if let Some(handle) = handle {
            window.focus(&handle, cx);
        }
    }

    pub(super) fn mini_candidate_raw_id(&self, index: usize) -> Option<u16> {
        self.trainer_view
            .registry
            .all_mini_candidates()
            .get(index)
            .map(|spec| spec.id.0)
    }

    pub(super) fn apply_mini_preset(&mut self, index: usize, cx: &mut Context<Self>) {
        match index {
            0 => {
                self.mini_toggles = MINI_PRESET_COMPACT.to_vec();
                self.mini_show_speed = false;
                self.mini_show_damage = false;
                self.mini_show_slots = true;
            }
            1 => {
                self.mini_toggles = FeatureRegistry::default_mini_ids();
                self.mini_show_speed = true;
                self.mini_show_damage = true;
                self.mini_show_slots = true;
            }
            2 => {
                self.mini_toggles = MINI_PRESET_FULL.to_vec();
                self.mini_show_speed = true;
                self.mini_show_damage = true;
                self.mini_show_slots = true;
            }
            _ => return,
        }
        self.persist_config();
        cx.notify();
    }

    pub(super) fn toggle_mini_feature(&mut self, raw_id: u16, cx: &mut Context<Self>) {
        if let Some(pos) = self.mini_toggles.iter().position(|&id| id == raw_id) {
            self.mini_toggles.remove(pos);
        } else {
            self.mini_toggles.push(raw_id);
        }
        self.persist_config();
        cx.notify();
    }

    pub(super) fn toggle_mini_bar(&mut self, index: usize, cx: &mut Context<Self>) {
        match index {
            0 => self.mini_show_speed = !self.mini_show_speed,
            1 => self.mini_show_damage = !self.mini_show_damage,
            2 => self.mini_show_slots = !self.mini_show_slots,
            _ => return,
        }
        self.persist_config();
        cx.notify();
    }
}
