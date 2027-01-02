use super::*;

impl AppShell {
    pub(super) fn open_settings_modal(&mut self, cx: &mut Context<Self>) {
        self.open_settings_modal_tab(SettingsTab::General, cx);
    }

    pub(super) fn close_settings(&mut self, cx: &mut Context<Self>) {
        if !self.show_settings_modal {
            return;
        }
        self.capturing_hotkey = None;
        self.hotkey_capture_error = None;
        self.show_settings_modal = false;
        self.settings_focus_ready = false;
        self.settings_return_to_gear = true;
        self.cancel_max_keep_prune(cx);
        cx.notify();
    }

    pub(super) fn open_settings_modal_tab(&mut self, tab: SettingsTab, cx: &mut Context<Self>) {
        self.modal_seq = self.modal_seq.wrapping_add(1);
        self.settings_tab = tab;
        self.settings_focus_ready = false;
        self.settings_return_to_gear = false;
        if self.saves.pending_max_keep_prune.is_some() {
            self.cancel_max_keep_prune(cx);
        }
        self.show_settings_modal = true;
        if tab == SettingsTab::Saves {
            self.refresh_vault_stats(cx);
        }
        cx.notify();
    }

    pub(super) fn settings_tab_index(&self) -> usize {
        match self.settings_tab {
            SettingsTab::General => 0,
            SettingsTab::Trainer => 1,
            SettingsTab::Hotkeys => 2,
            SettingsTab::Saves => 3,
        }
    }

    pub(super) fn select_settings_tab(&mut self, tab: SettingsTab, cx: &mut Context<Self>) {
        self.capturing_hotkey = None;
        self.hotkey_capture_error = None;
        self.settings_tab = tab;
        if tab == SettingsTab::Saves {
            self.refresh_vault_stats(cx);
        }
        cx.notify();
    }

    pub(super) fn select_settings_tab_index(&mut self, index: usize, cx: &mut Context<Self>) {
        let tab = match index % 4 {
            0 => SettingsTab::General,
            1 => SettingsTab::Trainer,
            2 => SettingsTab::Hotkeys,
            _ => SettingsTab::Saves,
        };
        self.select_settings_tab(tab, cx);
    }

    pub(super) fn general_settings_focus_order(&self) -> Vec<FocusHandle> {
        vec![
            self.settings_theme_focus[0].clone(),
            self.settings_theme_focus[1].clone(),
            self.launch_row_focus.clone(),
            self.settings_vis_items_focus.clone(),
            self.settings_vis_boss_focus.clone(),
            self.settings_autostart_focus.clone(),
            self.settings_close_behavior_focus[0].clone(),
            self.settings_close_behavior_focus[1].clone(),
            self.settings_close_behavior_focus[2].clone(),
        ]
    }

    pub(super) fn trainer_settings_focus_order(&self) -> Vec<FocusHandle> {
        let mut order = Vec::with_capacity(5 + self.settings_memory_feature_focus.len() + 4);
        order.push(self.settings_memory_reset_focus.clone());
        order.extend(self.settings_memory_group_focus.iter().cloned());
        order.extend(self.settings_memory_feature_focus.iter().cloned());
        order.push(self.settings_auto_mini_focus.clone());
        order.push(self.settings_mini_qsave_focus.clone());
        order.push(self.mini_cfg_row_focus.clone());
        order.push(self.hud_cfg_row_focus.clone());
        order
    }

    pub(super) fn hotkey_action_visible(&self, action: HotkeyAction) -> bool {
        if self.bound_only && self.hotkey_map.binding(action).is_none() {
            return false;
        }
        let query = self.hotkey_search_query.trim().to_lowercase();
        if query.is_empty() {
            return true;
        }
        let label = action.label(&self.trainer_view.registry).to_lowercase();
        let key = self.hotkey_map.binding(action).unwrap_or("").to_lowercase();
        label.contains(&query) || key.contains(&query)
    }

    pub(super) fn hotkeys_settings_items(&self) -> Vec<(SettingsHotkeyTarget, FocusHandle)> {
        let mut items = vec![
            (
                SettingsHotkeyTarget::Master,
                self.settings_hotkey_master_focus.clone(),
            ),
            (
                SettingsHotkeyTarget::Preset(0),
                self.settings_hotkey_preset_focus[0].clone(),
            ),
            (
                SettingsHotkeyTarget::Preset(1),
                self.settings_hotkey_preset_focus[1].clone(),
            ),
            (
                SettingsHotkeyTarget::Preset(2),
                self.settings_hotkey_preset_focus[2].clone(),
            ),
            (
                SettingsHotkeyTarget::Search,
                self.settings_hotkey_search_focus.clone(),
            ),
            (
                SettingsHotkeyTarget::BoundOnly,
                self.settings_hotkey_bound_only_focus.clone(),
            ),
        ];
        for focus in &self.settings_hotkey_action_focus {
            let action = focus.action;
            if !self.hotkey_action_visible(action) {
                continue;
            }
            items.push((SettingsHotkeyTarget::Binding(action), focus.binding.clone()));
            if self.hotkey_map.binding(action).is_some() {
                items.push((SettingsHotkeyTarget::Clear(action), focus.clear.clone()));
            }
        }
        items
    }

    pub(super) fn hotkeys_scroll_anchor(
        &self,
        target: SettingsHotkeyTarget,
    ) -> Option<ScrollAnchor> {
        match target {
            SettingsHotkeyTarget::Master => self.settings_hotkey_header_anchors.first().cloned(),
            SettingsHotkeyTarget::Preset(index) => {
                self.settings_hotkey_header_anchors.get(1 + index).cloned()
            }
            SettingsHotkeyTarget::Search => self.settings_hotkey_header_anchors.get(4).cloned(),
            SettingsHotkeyTarget::BoundOnly => self.settings_hotkey_header_anchors.get(5).cloned(),
            SettingsHotkeyTarget::Binding(action) | SettingsHotkeyTarget::Clear(action) => self
                .settings_hotkey_action_focus
                .iter()
                .find(|focus| focus.action == action)
                .map(|focus| focus.anchor.clone()),
        }
    }

    pub(super) fn hotkeys_settings_orphaned_focus(&self, window: &Window) -> bool {
        let items = self.hotkeys_settings_items();
        if items.iter().any(|(_, handle)| handle.is_focused(window)) {
            return false;
        }
        self.settings_hotkey_master_focus.is_focused(window)
            || self
                .settings_hotkey_preset_focus
                .iter()
                .any(|handle| handle.is_focused(window))
            || self.settings_hotkey_search_focus.is_focused(window)
            || self.settings_hotkey_bound_only_focus.is_focused(window)
            || self
                .settings_hotkey_action_focus
                .iter()
                .any(|focus| focus.binding.is_focused(window) || focus.clear.is_focused(window))
    }

    pub(super) fn saves_settings_items(&self) -> Vec<(SettingsSavesTarget, FocusHandle)> {
        let mut items = Vec::new();
        if !self.saves.picking_vault_dir {
            items.push((
                SettingsSavesTarget::VaultPick,
                self.settings_vault_pick_focus.clone(),
            ));
        }
        items.push((
            SettingsSavesTarget::VaultOpen,
            self.settings_vault_open_focus.clone(),
        ));
        if !self.saves.vault_dir.trim().is_empty() {
            items.push((
                SettingsSavesTarget::VaultReset,
                self.settings_vault_reset_focus.clone(),
            ));
        }
        for (index, handle) in self.settings_keep_focus.iter().enumerate() {
            items.push((SettingsSavesTarget::Keep(index), handle.clone()));
        }
        if self.saves.pending_max_keep_prune.is_some() {
            items.push((
                SettingsSavesTarget::PruneCancel,
                self.settings_keep_prune_cancel_focus.clone(),
            ));
            items.push((
                SettingsSavesTarget::PruneOk,
                self.settings_keep_prune_ok_focus.clone(),
            ));
        }
        items.push((
            SettingsSavesTarget::AutoBackup,
            self.settings_auto_backup_focus.clone(),
        ));
        let auto_enabled = self
            .saves
            .save_model
            .as_ref()
            .is_some_and(|m| m.state.settings.auto_backup_enabled);
        if auto_enabled {
            for (index, handle) in self.settings_interval_focus.iter().enumerate() {
                items.push((SettingsSavesTarget::Interval(index), handle.clone()));
            }
        }
        items.push((
            SettingsSavesTarget::OpenHotkeys,
            self.settings_saves_hotkeys_focus.clone(),
        ));
        if !self.saves.vault_stats_loading {
            items.push((
                SettingsSavesTarget::StatsRefresh,
                self.settings_stats_refresh_focus.clone(),
            ));
        }
        if self.saves.save_model.is_some() {
            items.push((
                SettingsSavesTarget::CleanupExpired,
                self.settings_cleanup_expired_focus.clone(),
            ));
        }
        items
    }

    pub(super) fn saves_scroll_anchor(&self, target: SettingsSavesTarget) -> Option<ScrollAnchor> {
        let index = match target {
            SettingsSavesTarget::VaultPick
            | SettingsSavesTarget::VaultOpen
            | SettingsSavesTarget::VaultReset => 0,
            SettingsSavesTarget::Keep(_) => 1,
            SettingsSavesTarget::PruneCancel | SettingsSavesTarget::PruneOk => 2,
            SettingsSavesTarget::AutoBackup => 3,
            SettingsSavesTarget::Interval(_) => 4,
            SettingsSavesTarget::OpenHotkeys => 5,
            SettingsSavesTarget::StatsRefresh | SettingsSavesTarget::CleanupExpired => 6,
        };
        self.settings_saves_anchors.get(index).cloned()
    }

    pub(super) fn saves_settings_orphaned_focus(&self, window: &Window) -> bool {
        let items = self.saves_settings_items();
        if items.iter().any(|(_, handle)| handle.is_focused(window)) {
            return false;
        }
        self.settings_vault_pick_focus.is_focused(window)
            || self.settings_vault_open_focus.is_focused(window)
            || self.settings_vault_reset_focus.is_focused(window)
            || self
                .settings_keep_focus
                .iter()
                .any(|handle| handle.is_focused(window))
            || self.settings_keep_prune_cancel_focus.is_focused(window)
            || self.settings_keep_prune_ok_focus.is_focused(window)
            || self.settings_auto_backup_focus.is_focused(window)
            || self
                .settings_interval_focus
                .iter()
                .any(|handle| handle.is_focused(window))
            || self.settings_saves_hotkeys_focus.is_focused(window)
            || self.settings_stats_refresh_focus.is_focused(window)
            || self.settings_cleanup_expired_focus.is_focused(window)
    }

    pub(super) fn current_keep_focus_index(&self) -> usize {
        let keep = self
            .saves
            .save_model
            .as_ref()
            .map(|m| m.state.settings.max_keep)
            .unwrap_or(saves_ops::KEEP_OPTIONS[1]);
        saves_ops::KEEP_OPTIONS
            .iter()
            .position(|value| *value == keep)
            .unwrap_or(1)
    }

    pub(super) fn general_settings_anchor_index(index: usize) -> usize {
        match index {
            0 | 1 => 0,
            2 => 1,
            3 => 2,
            4 => 3,
            5 => 4,
            _ => 5,
        }
    }

    pub(super) fn settings_scroll_anchor(
        &self,
        trainer: bool,
        index: usize,
    ) -> Option<ScrollAnchor> {
        if trainer {
            self.settings_trainer_anchors.get(index).cloned()
        } else {
            self.settings_general_anchors
                .get(Self::general_settings_anchor_index(index))
                .cloned()
        }
    }

    pub(super) fn trainer_settings_target_at(&self, index: usize) -> Option<SettingsTrainerTarget> {
        if index == 0 {
            return Some(SettingsTrainerTarget::MemoryReset);
        }
        if (1..=4).contains(&index) {
            let action = index - 1;
            return Some(SettingsTrainerTarget::MemoryGroup {
                page: action / 2,
                on: action.is_multiple_of(2),
            });
        }
        let feature_count = self.settings_memory_feature_focus.len();
        if index >= 5 && index < 5 + feature_count {
            let id = crate::trainer_memory::features().nth(index - 5)?;
            return Some(SettingsTrainerTarget::MemoryFeature(id));
        }
        match index.checked_sub(5 + feature_count)? {
            0 => Some(SettingsTrainerTarget::AutoMini),
            1 => Some(SettingsTrainerTarget::MiniQuickSave),
            2 => Some(SettingsTrainerTarget::MiniConfig),
            3 => Some(SettingsTrainerTarget::HudConfig),
            _ => None,
        }
    }

    pub(super) fn reset_memory_defaults(&mut self, cx: &mut Context<Self>) {
        self.client.change_memory(|m| m.defaults());
        self.client
            .show_toast("已恢复默认记忆设置，当前功能保持不变");
        cx.notify();
    }

    pub(super) fn toggle_memory_group(
        &mut self,
        page_index: usize,
        on: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(page) = crate::trainer_memory::PAGES.get(page_index).copied() else {
            return;
        };
        self.client.change_memory(|m| {
            for &id in page.features() {
                m.remember(id, on);
            }
        });
        cx.notify();
    }

    pub(super) fn toggle_memory_feature(&mut self, id: FeatureId, cx: &mut Context<Self>) {
        self.client
            .change_memory(|m| m.remember(id, !m.remembers(id)));
        cx.notify();
    }

    pub(super) fn toggle_auto_mini_in_world(&mut self, cx: &mut Context<Self>) {
        self.auto_mini_in_world = !self.auto_mini_in_world;
        self.persist_config();
        cx.notify();
    }

    pub(super) fn toggle_mini_quick_save(&mut self, cx: &mut Context<Self>) {
        self.mini_show_quick_save = !self.mini_show_quick_save;
        self.persist_config();
        cx.notify();
    }

    pub(super) fn toggle_settings_module(&mut self, module: ModuleId, cx: &mut Context<Self>) {
        if self.hidden_modules.contains(&module) {
            self.hidden_modules.remove(&module);
            self.ensure_module_cache(module);
        } else {
            self.hidden_modules.insert(module);
            if self.active_module == module {
                self.navigate(ModuleId::Trainer);
            }
        }
        if module == ModuleId::ItemSpawner {
            self.client
                .set_item_tab_enabled(!self.hidden_modules.contains(&module));
        }
        self.persist_config();
        cx.notify();
    }

    pub(super) fn select_close_behavior(
        &mut self,
        behavior: CloseBehavior,
        cx: &mut Context<Self>,
    ) {
        self.desktop.close_behavior = behavior;
        self.persist_config();
        cx.notify();
    }
}
