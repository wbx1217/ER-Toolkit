use super::*;
use crate::panels::saves::SaveAction;
use gracevault_model::{ProfileKey, ToastAction, ToastTone, UndoDelete};

enum Action {
    Delete(ProfileKey, UndoDelete),
    Restore(i64),
    Open(PathBuf),
    View(i64),
    Close,
    None,
}

struct Message {
    id: usize,
    text: String,
    action: Action,
    tone: ToastTone,
    deadline: Option<Instant>,
    paused: Option<Duration>,
}

impl Message {
    fn hover(&mut self, hovered: bool, now: Instant) {
        if hovered {
            if let Some(end) = self.deadline.take() {
                self.paused = Some(end.saturating_duration_since(now));
            }
        } else if let Some(left) = self.paused.take() {
            self.deadline = Some(now + left);
        }
    }
}

#[derive(Default)]
pub(super) struct Feedback {
    seq: usize,
    messages: Vec<Message>,
}

const MAX_VISIBLE_TOASTS: usize = 3;

impl Feedback {
    fn push(&mut self, text: String, action: Action) {
        let tone = if matches!(action, Action::Close) {
            ToastTone::Error
        } else {
            ToastTone::Success
        };
        self.push_with_tone(text, action, tone);
    }

    fn push_with_tone(&mut self, text: String, action: Action, tone: ToastTone) {
        let seconds = match action {
            Action::None => Some(2),
            Action::Restore(_) => Some(8),
            Action::Close => None,
            _ => Some(6),
        };
        // Only the latest deletion and latest restore have live undo tokens.
        self.messages
            .retain(|m| std::mem::discriminant(&m.action) != std::mem::discriminant(&action));
        self.seq = self.seq.wrapping_add(1);
        self.messages.push(Message {
            id: self.seq,
            text,
            action,
            tone,
            deadline: seconds.map(|s| Instant::now() + Duration::from_secs(s)),
            paused: None,
        });
    }

    fn visible_indices(&self, limit: usize) -> Vec<usize> {
        if self.messages.len() <= limit {
            return (0..self.messages.len()).collect();
        }
        let mut chosen = Vec::with_capacity(limit);
        for (index, message) in self.messages.iter().enumerate().rev() {
            if chosen.len() >= limit {
                break;
            }
            if matches!(message.action, Action::Close) {
                chosen.push(index);
            }
        }
        for index in (0..self.messages.len()).rev() {
            if chosen.len() >= limit {
                break;
            }
            if !chosen.contains(&index) {
                chosen.push(index);
            }
        }
        chosen.sort_unstable();
        chosen
    }
    pub(super) fn clear_actions(&mut self) {
        self.messages.retain(|m| matches!(m.action, Action::Close));
    }
    pub(super) fn success(&mut self, label: &str) {
        self.push(label.into(), Action::None);
    }
    pub(super) fn error(&mut self, text: impl Into<String>) {
        self.push(text.into(), Action::Close);
    }
    pub(super) fn exported(&mut self, filename: String, dir: PathBuf) {
        self.push(format!("已导出：{filename}"), Action::Open(dir));
    }
    pub(super) fn restored(&mut self, undo: bool, bound: Option<i64>) {
        self.messages
            .retain(|m| !matches!(m.action, Action::Restore(_)));
        if undo {
            self.success("已撤销还原");
        } else {
            self.push(
                "已还原存档".into(),
                bound.map_or(Action::None, Action::Restore),
            );
        }
    }
    pub(super) fn expire(&mut self, now: Instant) -> bool {
        let count = self.messages.len();
        self.messages
            .retain(|m| m.deadline.is_none_or(|end| now < end));
        self.messages.len() != count
    }
}

impl AppShell {
    pub(super) fn collect_feedback(&mut self) {
        let Some(model) = &mut self.saves.save_model else {
            return;
        };
        let state = &mut model.state;
        self.feedback.messages.retain(|m| match &m.action {
            Action::Delete(key, undo) => {
                state.active_key().as_ref() == Some(key) && state.is_deleted(undo.id)
            }
            Action::Restore(id) => state.success_state().and_then(|s| s.bound_rp_id) == Some(*id),
            Action::View(id) => state.snapshots.iter().any(|r| r.id == *id && !r.deleted),
            _ => true,
        });
        let Some(t) = state.toast.take() else { return };
        let action = match t.action {
            Some(ToastAction::UndoDelete(id)) => {
                // Detach the model's single toast token so a subsequent save
                // cannot invalidate the independent six-second undo action.
                if let Some(undo) = state.undo_delete.take()
                    && undo.id == id
                    && let Some(key) = state.active_key()
                {
                    self.feedback
                        .push_with_tone("已移至回收站".into(), Action::Delete(key, undo), t.tone);
                    return;
                }
                Action::None
            }
            Some(ToastAction::ViewSaved(id)) => Action::View(id),
            Some(ToastAction::UndoSave(_)) => {
                state.undo_save = None;
                Action::None
            }
            None if t.tone == ToastTone::Error => Action::Close,
            None => Action::None,
        };
        self.feedback.push_with_tone(t.text, action, t.tone);
    }

    fn activate_feedback(&mut self, id: usize, cx: &mut Context<Self>) {
        self.collect_feedback();
        self.feedback.expire(Instant::now());
        let Some(index) = self.feedback.messages.iter().position(|m| m.id == id) else {
            return;
        };
        if matches!(
            self.feedback.messages[index].action,
            Action::Delete(..) | Action::Restore(_)
        ) && self
            .saves
            .save_model
            .as_ref()
            .is_none_or(|m| !m.state.busy.is_idle())
        {
            return;
        }
        match self.feedback.messages.remove(index).action {
            Action::Delete(_, undo) => {
                if let Some(model) = &mut self.saves.save_model {
                    let id = undo.id;
                    model.state.undo_delete = Some(undo);
                    model.undo_delete_from_toast(id);
                    self.saves.last_vault_version = model.service().state_version();
                    self.sync_tray();
                }
            }
            Action::Restore(_) => self.handle_save_action(SaveAction::UndoRestore, cx),
            Action::View(id) => self.handle_save_action(SaveAction::SelectSnapshot(id), cx),
            Action::Open(path) => {
                if let Err(e) = win32::open_folder_in_explorer(&path) {
                    self.feedback.error(e);
                }
            }
            Action::Close | Action::None => {}
        }
        cx.notify();
    }

    fn client_toast_row(&self, p: Palette) -> Option<AnyElement> {
        let toast = self.snap.toast.clone()?;
        let tone = self.snap.toast_tone;
        let (icon_name, icon_color) = toast_tone_icon(p, tone);
        let client = self.client.clone();
        let el = toast_surface(p, tone)
            .id("client-toast")
            .py(px(8.0))
            .font_weight(FontWeight::NORMAL)
            .child(icon(icon_name, 14.0, icon_color))
            .child(div().min_w_0().child(toast))
            .child(dismiss_icon_btn(
                "client-toast-close",
                14.0,
                p.text_secondary,
                p,
                move |_, _| client.dismiss_toast(),
            ));
        if win32::animations_enabled() {
            let seq = self.toast_seq;
            Some(
                el.with_animation(
                    ("toast-in", seq),
                    Animation::new(Duration::from_millis(160)).with_easing(ease_out_quint()),
                    |el, delta| el.opacity(delta),
                )
                .into_any_element(),
            )
        } else {
            Some(el.into_any_element())
        }
    }

    pub(super) fn toast_overlay(&self, p: Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let client = self.client_toast_row(p);
        let feedback_slots = MAX_VISIBLE_TOASTS.saturating_sub(usize::from(client.is_some()));
        let visible = self.feedback.visible_indices(feedback_slots);
        if client.is_none() && visible.is_empty() {
            return None;
        }
        let mut stack = div()
            .absolute()
            .bottom_3()
            .left_0()
            .right_0()
            .px_3()
            .flex()
            .flex_col()
            .items_center()
            .gap_2()
            .children(client);
        for index in visible {
            let msg = &self.feedback.messages[index];
            let id = msg.id;
            let tone = msg.tone;
            let error_tone = tone == ToastTone::Error;
            let (icon_name, icon_color) = toast_tone_icon(p, tone);
            let label = match msg.action {
                Action::Delete(..) => Some("撤销"),
                Action::Restore(_) => Some("撤销还原"),
                Action::Open(_) => Some("打开目录"),
                Action::View(_) => Some("查看"),
                Action::Close | Action::None => None,
            };
            let mut row = toast_surface(p, tone)
                .id(("vault-toast", id))
                .py(px(8.0))
                .child(icon(icon_name, 14.0, icon_color))
                .child(div().min_w_0().child(msg.text.clone()));
            if error_tone {
                let ent = cx.entity().clone();
                row = row.child(dismiss_icon_btn(
                    ("vault-toast-close", id),
                    14.0,
                    p.text_secondary,
                    p,
                    move |_, cx| {
                        ent.update(cx, |shell, cx| shell.activate_feedback(id, cx));
                    },
                ));
            } else if let Some(label) = label {
                row = row
                    .on_hover(cx.listener(move |shell, hover, _, _| {
                        if let Some(m) = shell.feedback.messages.iter_mut().find(|m| m.id == id) {
                            m.hover(*hover, Instant::now());
                        }
                    }))
                    .child(
                        div()
                            .id(("vault-action", id))
                            .flex_shrink_0()
                            .cursor_pointer()
                            .p(px(4.))
                            .rounded_sm()
                            .occlude()
                            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                cx.stop_propagation()
                            })
                            .hover(move |s| s.bg(p.surface_hover))
                            .tooltip(move |w, cx| simple_tooltip(label, w, cx))
                            .on_click(cx.listener(move |shell, _, _, cx| {
                                cx.stop_propagation();
                                shell.activate_feedback(id, cx);
                            }))
                            .child(
                                div()
                                    .text_color(p.accent)
                                    .font_weight(FontWeight::NORMAL)
                                    .underline()
                                    .child(label),
                            ),
                    );
            }
            stack = stack.child(row);
        }
        Some(stack.into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::{Action, Duration, Feedback, Instant, Message, ToastTone};

    #[test]
    fn transient_updates_coalesce_without_replacing_undo_or_error() {
        let mut f = Feedback::default();
        f.restored(false, Some(42));
        f.success("已保存存档");
        f.success("已保存并收藏");
        f.error("保存失败");
        assert_eq!(f.messages.len(), 3);
        let now = Instant::now();
        assert!(f.expire(now + Duration::from_secs(3)));
        assert!(matches!(f.messages[0].action, Action::Restore(42)));
        assert!(f.expire(now + Duration::from_secs(9)));
        assert_eq!(f.messages.len(), 1);
        assert!(matches!(f.messages[0].action, Action::Close));
    }

    #[test]
    fn hover_resumes_remaining_time_and_stale_restore_is_removed() {
        let mut f = Feedback::default();
        f.restored(false, Some(1));
        let end = f.messages[0].deadline.unwrap();
        f.messages[0].hover(true, end - Duration::from_secs(1));
        let later = end + Duration::from_secs(15);
        assert!(!f.expire(later));
        f.messages[0].hover(false, later);
        assert_eq!(f.messages[0].deadline, Some(later + Duration::from_secs(1)));
        f.restored(false, Some(2));
        assert_eq!(f.messages.len(), 1);
        assert!(matches!(f.messages[0].action, Action::Restore(2)));
        f.restored(true, None);
        assert!(f.messages.iter().all(|m| matches!(m.action, Action::None)));
    }

    #[test]
    fn delete_action_is_bound_to_last_snapshot_and_expires_in_six_seconds() {
        use gracevault_model::{ProfileKey, UiViewSnapshot, UndoDelete};
        let mut f = Feedback::default();
        let start = Instant::now();
        for id in [11, 12] {
            let undo = UndoDelete {
                id,
                prev: UiViewSnapshot::from_view(&Default::default()),
                was_rp: false,
            };
            f.push(
                "已移至回收站".into(),
                Action::Delete(ProfileKey::new("123", "ER0000.sl2"), undo),
            );
        }
        f.success("已保存存档");
        f.expire(start + Duration::from_secs(5));
        assert_eq!(f.messages.len(), 1);
        assert!(matches!(&f.messages[0].action, Action::Delete(_, undo) if undo.id == 12));
        assert!(f.expire(Instant::now() + Duration::from_secs(6)));
        assert!(f.messages.is_empty());
    }

    #[test]
    fn visible_toasts_prioritize_errors_and_newest_messages() {
        let message = |id: usize, action, tone| Message {
            id,
            text: format!("message {id}"),
            action,
            tone,
            deadline: None,
            paused: None,
        };
        let f = Feedback {
            messages: vec![
                message(1, Action::None, ToastTone::Success),
                message(2, Action::None, ToastTone::Success),
                message(3, Action::Close, ToastTone::Error),
                message(4, Action::None, ToastTone::Success),
                message(5, Action::None, ToastTone::Info),
            ],
            ..Feedback::default()
        };
        assert_eq!(f.visible_indices(3), vec![2, 3, 4]);
        assert_eq!(f.visible_indices(1), vec![2]);
        assert!(f.visible_indices(0).is_empty());

        let recent = Feedback {
            messages: (1..=4)
                .map(|id| message(id, Action::None, ToastTone::Success))
                .collect(),
            ..Feedback::default()
        };
        assert_eq!(recent.visible_indices(3), vec![1, 2, 3]);
    }
}
