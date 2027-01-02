use crate::shell::type_scale;
use gpui_kit::assets::IconName;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{Sizable, Size};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use gracevault_core::desktop::CloseBehavior;

use crate::hotkeys::HotkeyAction;

use super::AppShell;
use super::saves_ops::{INTERVAL_OPTIONS, KEEP_OPTIONS};
use super::ui::{
    DialogTone, ModalSize, ModalSpec, Palette, action_btn_focus, checkbox_mark, control_row, dialog_btn, icon,
    modal_footer, seg_item_focus, segmented_shell, setting_row, setting_row_interactive,
};

fn fmt_mb(b: u64) -> String {
    format!("{:.1} MB", b as f64 / (1024.0 * 1024.0))
}

impl AppShell {
    pub(super) fn settings_saves_tab(&self, p: Palette, cx: &mut Context<Self>) -> AnyElement {
        let (max_keep, enabled, interval) = self
            .saves
            .save_model
            .as_ref()
            .map(|m| {
                let cfg = &m.state.settings;
                (cfg.max_keep, cfg.auto_backup_enabled, cfg.interval_minutes)
            })
            .unwrap_or((0, false, 10));
        let vault_path_str = self.current_vault_dir_path().display().to_string();
        let is_custom = !self.saves.vault_dir.trim().is_empty();
        let ent_pick = cx.entity().clone();
        let ent_open = cx.entity().clone();
        let ent_reset = cx.entity().clone();
        let ent_refresh = cx.entity().clone();
        let ent_clean = cx.entity().clone();
        let auto_backup_focus = self.settings_auto_backup_focus.clone();
        let hotkeys_focus = self.settings_saves_hotkeys_focus.clone();

        let mut keep_seg = segmented_shell(p);
        for (idx, val) in KEEP_OPTIONS.into_iter().enumerate() {
            let ent = cx.entity().clone();
            keep_seg = keep_seg.child(seg_item_focus(
                ("save-keep-opt", idx),
                format!("{val}"),
                max_keep == val,
                true,
                p,
                &self.settings_keep_focus[idx],
                move |cx| {
                    ent.update(cx, |this, cx| this.apply_max_keep(val, cx));
                },
            ));
        }

        let stats_text = if self.saves.vault_stats_loading {
            "正在统计空间占用".to_string()
        } else if let Some(st) = &self.saves.vault_stats {
            format!(
                "备份 {} · 还原前备份 {} · 回收站 {}｜快照 {} · 缩略图 {} · 索引 {} · 合计 {}（节省 {}%）",
                st.active_count,
                st.restore_point_count,
                st.recycle_count,
                fmt_mb(st.stored_blob_bytes),
                fmt_mb(st.thumb_bytes),
                fmt_mb(st.index_bytes),
                fmt_mb(st.total_disk_bytes()),
                st.savings_percent()
            )
        } else {
            "点击刷新统计查看占用情况".to_string()
        };

        let save_hk_summary = if !self.trainer_view.hotkeys.enabled {
            "全局热键已停用".to_string()
        } else {
            format!(
                "保存 {} · 收藏 {} · 还原 {}",
                self.trainer_view
                    .hotkeys
                    .binding(HotkeyAction::SaveCurrent)
                    .unwrap_or("未绑定"),
                self.trainer_view
                    .hotkeys
                    .binding(HotkeyAction::StarSave)
                    .unwrap_or("未绑定"),
                self.trainer_view
                    .hotkeys
                    .binding(HotkeyAction::QuickRestore)
                    .unwrap_or("未绑定"),
            )
        };

        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .id("save-settings-vault-section")
                    .anchor_scroll(Some(self.settings_saves_anchors[0].clone()))
                    .px_4()
                    .py(px(10.0))
                    .border_b_1()
                    .border_color(p.border_subtle)
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(icon(IconName::FolderOpen, 13.0, p.muted))
                                    .child(div().text_size(px(type_scale::BODY)).text_color(p.text).child("存档目录")),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(4.0))
                                    .child(action_btn_focus(
                                        "vault-dir-pick",
                                        None,
                                        "更改目录",
                                        !self.saves.picking_vault_dir,
                                        p,
                                        &self.settings_vault_pick_focus,
                                        move |cx| {
                                            ent_pick.update(cx, |this, cx| {
                                                this.pick_and_switch_vault_dir(cx);
                                            });
                                        },
                                    ))
                                    .child(action_btn_focus(
                                        "vault-dir-open",
                                        None,
                                        "打开",
                                        true,
                                        p,
                                        &self.settings_vault_open_focus,
                                        move |cx| {
                                            ent_open.update(cx, |this, cx| {
                                                this.open_current_vault_dir(cx);
                                            });
                                        },
                                    ))
                                    .when(is_custom, |d| {
                                        d.child(action_btn_focus(
                                            "vault-dir-reset",
                                            None,
                                            "默认",
                                            true,
                                            p,
                                            &self.settings_vault_reset_focus,
                                            move |cx| {
                                                ent_reset.update(cx, |this, cx| {
                                                    this.apply_vault_dir_switch(None, true, cx);
                                                });
                                            },
                                        ))
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .px_2()
                            .py(px(4.0))
                            .rounded_sm()
                            .bg(p.bg)
                            .border_1()
                            .border_color(p.border_subtle)
                            .text_size(px(type_scale::META))
                            .text_color(p.text_secondary)
                            .truncate()
                            .child(vault_path_str),
                    )
                    .when_some(self.saves.vault_switch_error.clone(), |d, err| {
                        d.child(div().text_size(px(type_scale::META)).text_color(p.red).child(err))
                    }),
            )
            .child(
                div()
                    .id("save-settings-keep-section")
                    .anchor_scroll(Some(self.settings_saves_anchors[1].clone()))
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .px_4()
                    .py(px(8.0))
                    .border_b_1()
                    .border_color(p.border_subtle)
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .items_center()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .text_size(px(type_scale::BODY))
                                            .text_color(p.text)
                                            .child("自动备份保留上限"),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(type_scale::META))
                                            .text_color(p.muted)
                                            .child("仅裁剪自动备份；手动与收藏快照不裁剪"),
                                    ),
                            )
                            .child(keep_seg),
                    )
                    .when_some(self.saves.pending_max_keep_prune, |d, (keep, count)| {
                        let ent_ok = cx.entity().clone();
                        let ent_cancel = cx.entity().clone();
                        d.child(
                            div()
                                .id("save-settings-prune-alert")
                                .anchor_scroll(Some(self.settings_saves_anchors[2].clone()))
                                .px(px(8.0))
                                .py(px(6.0))
                                .rounded_sm()
                                .bg(p.amber_soft)
                                .border_1()
                                .border_color(p.amber_border)
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(5.0))
                                        .text_size(px(type_scale::META))
                                        .text_color(p.amber)
                                        .child(icon(IconName::TriangleAlert, 12.0, p.amber))
                                        .child(format!(
                                            "降低上限至 {keep} 份将立即清理 {count} 份较旧的自动备份"
                                        )),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(4.0))
                                        .child(action_btn_focus(
                                            "save-keep-prune-cancel",
                                            None,
                                            "取消",
                                            true,
                                            p,
                                            &self.settings_keep_prune_cancel_focus,
                                            move |cx| {
                                                ent_cancel.update(cx, |this, cx| {
                                                    this.cancel_max_keep_prune(cx);
                                                });
                                            },
                                        ))
                                        .child(action_btn_focus(
                                            "save-keep-prune-ok",
                                            Some(IconName::Check),
                                            "确认裁剪",
                                            true,
                                            p,
                                            &self.settings_keep_prune_ok_focus,
                                            move |cx| {
                                                ent_ok.update(cx, |this, cx| {
                                                    this.confirm_max_keep_prune(cx);
                                                });
                                            },
                                        )),
                                ),
                        )
                    }),
            )
            .child(
                setting_row_interactive(
                    setting_row("auto-backup-row", p)
                        .anchor_scroll(Some(self.settings_saves_anchors[3].clone()))
                        .track_focus(&self.settings_auto_backup_focus)
                        .gap_2(),
                    p,
                )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        window.focus(&auto_backup_focus, cx);
                        let next = !enabled;
                        let iv = interval;
                        this.apply_auto_backup_settings(next, iv, cx);
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .child(icon(IconName::Clock, 13.0, p.muted))
                                    .child(div().text_size(px(type_scale::BODY)).text_color(p.text).child("后台自动备份")),
                            )
                            .child(
                                div()
                                    .pl(px(19.0))
                                    .text_size(px(type_scale::META))
                                    .text_color(p.muted)
                                    .child("进退游戏与定时自动留档（含游戏截图缩略图）"),
                            ),
                    )
                    .child(
                        Switch::new("sw-auto-backup")
                            .with_size(Size::Medium)
                            .tab_stop(false)
                            .checked(enabled)
                            .color(p.green),
                    ),
            )
            .child({
                let mut iv_seg = segmented_shell(p);
                for (idx, mins) in INTERVAL_OPTIONS.into_iter().enumerate() {
                    let ent = cx.entity().clone();
                    iv_seg = iv_seg.child(seg_item_focus(
                        ("save-iv-opt", idx),
                        format!("{mins} 分钟"),
                        interval == mins,
                        enabled,
                        p,
                        &self.settings_interval_focus[idx],
                        move |cx| {
                            ent.update(cx, |this, cx| {
                                let en = enabled;
                                this.apply_auto_backup_settings(en, mins, cx);
                            });
                        },
                    ));
                }
                control_row("save-settings-interval-row", p)
                    .anchor_scroll(Some(self.settings_saves_anchors[4].clone()))
                    .child(div().text_size(px(type_scale::BODY)).text_color(p.text).child("定时备份间隔"))
                    .child(iv_seg)
            })
            .child(
                setting_row_interactive(
                    setting_row("save-open-hotkeys-row", p)
                        .anchor_scroll(Some(self.settings_saves_anchors[5].clone()))
                        .track_focus(&self.settings_saves_hotkeys_focus)
                        .gap_2(),
                    p,
                )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        window.focus(&hotkeys_focus, cx);
                        this.open_hotkeys_modal(cx);
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .child(icon(IconName::Keyboard, 13.0, p.muted))
                                    .child(div().text_size(px(type_scale::BODY)).text_color(p.text).child("存档快捷键")),
                            )
                            .child(
                                div()
                                    .pl(px(19.0))
                                    .text_size(px(type_scale::META))
                                    .text_color(p.muted)
                                    .child(save_hk_summary),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .text_size(px(type_scale::META))
                            .text_color(p.muted)
                            .child("去设置")
                            .child(icon(IconName::ChevronRight, 13.0, p.muted)),
                    ),
            )
            .child(
                div()
                    .id("save-settings-storage-section")
                    .anchor_scroll(Some(self.settings_saves_anchors[6].clone()))
                    .px_4()
                    .py(px(9.0))
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .when(self.saves.vault_stats_loading, |row| {
                                row.child(icon(IconName::LoaderCircle, 14.0, p.accent_ink))
                            })
                            .child(
                                div()
                                    .text_size(px(type_scale::META))
                                    .text_color(if self.saves.vault_stats_loading {
                                        p.accent_ink
                                    } else {
                                        p.text_secondary
                                    })
                                    .child(stats_text),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(action_btn_focus(
                                "vault-stats-refresh",
                                Some(IconName::RefreshCw),
                                "刷新统计",
                                !self.saves.vault_stats_loading,
                                p,
                                &self.settings_stats_refresh_focus,
                                move |cx| {
                                    ent_refresh.update(cx, |this, cx| {
                                        this.refresh_vault_stats(cx);
                                    });
                                },
                            ))
                            .child(action_btn_focus(
                                "vault-cleanup-expired",
                                Some(IconName::Trash),
                                "清理冗余与过期项",
                                self.saves.save_model.is_some(),
                                p,
                                &self.settings_cleanup_expired_focus,
                                move |cx| {
                                    ent_clean.update(cx, |this, cx| {
                                        this.trigger_cleanup_expired(cx);
                                    });
                                },
                            )),
                    ),
            )
            .into_any_element()
    }

    pub(super) fn close_confirm_modal(
        &self,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let ent_tray = cx.entity().clone();
        let ent_exit = cx.entity().clone();
        let remember = self.desktop.close_confirm_remember;

        let content = div()
            .p_4()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(
                div()
                    .text_size(px(type_scale::CONTROL))
                    .text_color(p.text_secondary)
                    .child("最小化到托盘会继续保持修改器开关、敌情面板与后台自动备份运行；直接退出会先等待当前备份完成，并还原修改器临时修改。"),
            )
            .child(
                div()
                    .id("close-remember-row")
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .w_full()
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.desktop.close_confirm_remember = !this.desktop.close_confirm_remember;
                        cx.notify();
                    }))
                    .child(checkbox_mark(remember, p))
                    .child(
                        div()
                            .text_size(px(type_scale::CONTROL))
                            .text_color(p.text_secondary)
                            .child("记住我的选择"),
                    ),
            );
        let body = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(content)
            .child(
                modal_footer(p)
                    .justify_end()
                    .child(
                        dialog_btn(
                            "close-opt-exit",
                            "退出程序",
                            DialogTone::Secondary,
                            true,
                            p,
                            move |cx| {
                                ent_exit.update(cx, |this, cx| {
                                    if this.desktop.close_confirm_remember {
                                        this.desktop.close_behavior = CloseBehavior::Exit;
                                        this.persist_config();
                                    }
                                    this.desktop.show_close_confirm_modal = false;
                                    this.perform_real_exit(cx);
                                });
                            },
                        )
                        .track_focus(&self.close_confirm_exit_focus),
                    )
                    .child(
                        dialog_btn(
                            "close-opt-tray",
                            "最小化到托盘",
                            DialogTone::Primary,
                            true,
                            p,
                            move |cx| {
                                ent_tray.update(cx, |this, cx| {
                                    if this.desktop.close_confirm_remember {
                                        this.desktop.close_behavior = CloseBehavior::Tray;
                                        this.persist_config();
                                    }
                                    this.desktop.show_close_confirm_modal = false;
                                    this.hide_to_tray();
                                    cx.notify();
                                });
                            },
                        )
                        .track_focus(&self.close_confirm_primary_focus),
                    ),
            );

        self.modal_backdrop(
            ModalSpec::new(
                "close-confirm-modal",
                ModalSize::Compact,
                IconName::Info,
                "关闭窗口",
            ),
            body,
            p,
            |this, _| this.desktop.show_close_confirm_modal = false,
            cx,
        )
    }
}
