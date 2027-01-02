use super::*;
impl TrainerClient {
    pub fn toggle_bool(&self, id: FeatureId, toast_label: Option<&str>) -> Option<bool> {
        let mut result: Option<(u64, bool)> = None;
        update_shared(&self.state, &self.version, |g| {
            if g.closing
                || g.restoring_save
                || !memory::configurable(id)
                || (g.snap.ready() && !g.snap.is_feature_available(id))
            {
                return false;
            }
            let next = if id == ids::AUTO_PICKUP_SKIP_MINE_STONES {
                g.snap.memory.last(id) != Some(1.)
            } else if g.snap.ready() {
                !g.snap.telemetry.active_toggles.contains(&id)
            } else {
                !g.snap.memory.enabled(id)
            };
            g.snap.memory.set(id, next as u8 as f32);
            if !g.snap.ready() {
                result = Some((0, next));
                return true;
            }
            let seq = g.pending.alloc_seq();
            g.pending.bools.insert(id, (next, seq));
            set_toggle_in_vec(&mut g.snap.telemetry.active_toggles, id, next);
            result = Some((seq, next));
            true
        });
        let (seq, next) = result?;
        if seq == 0 {
            if let Some(label) = toast_label {
                self.show_toast(format!(
                    "{label}：{}",
                    if next {
                        "进入游戏后开启"
                    } else {
                        "已关闭"
                    }
                ));
            }
            return Some(next);
        }
        let toast_on_ok =
            toast_label.map(|label| format!("{label}：{}", if next { "已开启" } else { "已关闭" }));
        let _ = self.tx.send(UiCommand::SetFeature {
            seq,
            id,
            value: FeatureValue::Bool(next),
            toast_on_ok,
        });
        Some(next)
    }

    pub fn toggle_pickup_mask_bit(&self, bit: u8) {
        let mut out: Option<(u64, u8)> = None;
        update_shared(&self.state, &self.version, |g| {
            if g.closing
                || g.restoring_save
                || (g.snap.ready() && !g.snap.is_feature_available(ids::AUTO_PICKUP_MASK))
            {
                return false;
            }
            let next = (g
                .snap
                .memory
                .last(ids::AUTO_PICKUP_MASK)
                .unwrap_or(pickup_mask::DEFAULT as f32) as u8
                ^ bit)
                & pickup_mask::ALL;
            g.snap.memory.set(ids::AUTO_PICKUP_MASK, next.into());
            if !g.snap.ready() {
                return true;
            }
            let seq = g.pending.alloc_seq();
            g.pending.auto_pickup_mask = Some((next, seq));
            g.snap.telemetry.auto_pickup_mask = next;
            out = Some((seq, next));
            true
        });
        if let Some((seq, next)) = out {
            let _ = self.tx.send(UiCommand::SetFeature {
                seq,
                id: ids::AUTO_PICKUP_MASK,
                value: FeatureValue::Int(next as i64),
                toast_on_ok: None,
            });
        }
    }

    pub fn adjust_int(&self, id: FeatureId, delta: i64, min: i64, max: i64) {
        let mut out: Option<(u64, i64)> = None;
        update_shared(&self.state, &self.version, |g| {
            if g.closing
                || g.restoring_save
                || !g.snap.connected
                || !g.snap.telemetry.in_world
                || !g.snap.is_feature_available(id)
            {
                return false;
            }
            let cur = match id {
                ids::SCADUTREE_BLESSING => g.snap.telemetry.scadutree_blessing as i64,
                ids::SPIRIT_ASH_BLESSING => g.snap.telemetry.spirit_ash_blessing as i64,
                _ => return false,
            };
            let next = cur.saturating_add(delta).clamp(min, max);
            let seq = g.pending.alloc_seq();
            match id {
                ids::SCADUTREE_BLESSING => {
                    let v = next as u8;
                    g.pending.scadutree_blessing = Some((v, seq));
                    g.snap.telemetry.scadutree_blessing = v;
                }
                ids::SPIRIT_ASH_BLESSING => {
                    let v = next as u8;
                    g.pending.spirit_ash_blessing = Some((v, seq));
                    g.snap.telemetry.spirit_ash_blessing = v;
                }
                _ => return false,
            }
            out = Some((seq, next));
            true
        });
        if let Some((seq, next)) = out {
            let _ = self.tx.send(UiCommand::SetFeature {
                seq,
                id,
                value: FeatureValue::Int(next),
                toast_on_ok: None,
            });
        }
    }

    pub fn toggle_parry_bit(&self, bit: u8) {
        self.update_int(ids::PARRY_DISPLAY, |memory| {
            i64::from(
                memory
                    .last(ids::PARRY_DISPLAY)
                    .unwrap_or(er_protocol::parry_display::PRACTICE as f32) as u8
                    ^ bit,
            )
        });
    }
    pub fn set_int(&self, id: FeatureId, val: i64) {
        self.update_int(id, |_| val);
    }
    fn update_int(&self, id: FeatureId, value: impl FnOnce(&TrainerMemory) -> i64) {
        let mut val = 0;
        let mut seq_out = None;
        update_shared(&self.state, &self.version, |g| {
            if g.closing || g.restoring_save || (g.snap.ready() && !g.snap.is_feature_available(id))
            {
                return false;
            }
            val = value(&g.snap.memory);
            if memory::configurable(id) {
                g.snap.memory.set(id, val as f32);
                if !g.snap.ready() {
                    return true;
                }
            } else if !g.snap.ready() {
                return false;
            }
            let seq = g.pending.alloc_seq();
            seq_out = Some(seq);
            match id {
                ids::LIGHT_MODE => {
                    let next = val.clamp(0, 3) as u8;
                    g.pending.light_mode = Some((next, seq));
                    let c = g.snap.telemetry.light_mode != next;
                    g.snap.telemetry.light_mode = next;
                    c
                }
                ids::PARRY_DISPLAY => {
                    let next = (val as u8) & er_protocol::parry_display::ANALYSIS;
                    g.pending.parry_display = Some((next, seq));
                    let changed = g.snap.telemetry.parry_display != next;
                    g.snap.telemetry.parry_display = next;
                    changed
                }
                ids::AUTO_PICKUP_MASK => {
                    let next = (val as u8) & pickup_mask::ALL;
                    g.pending.auto_pickup_mask = Some((next, seq));
                    let c = g.snap.telemetry.auto_pickup_mask != next;
                    g.snap.telemetry.auto_pickup_mask = next;
                    c
                }
                ids::SCADUTREE_BLESSING => {
                    let next = val.clamp(0, 20) as u8;
                    g.pending.scadutree_blessing = Some((next, seq));
                    let c = g.snap.telemetry.scadutree_blessing != next;
                    g.snap.telemetry.scadutree_blessing = next;
                    c
                }
                ids::SPIRIT_ASH_BLESSING => {
                    let next = val.clamp(0, 10) as u8;
                    g.pending.spirit_ash_blessing = Some((next, seq));
                    let c = g.snap.telemetry.spirit_ash_blessing != next;
                    g.snap.telemetry.spirit_ash_blessing = next;
                    c
                }
                _ => false,
            }
        });
        if let Some(seq) = seq_out {
            let _ = self.tx.send(UiCommand::SetFeature {
                seq,
                id,
                value: FeatureValue::Int(val),
                toast_on_ok: (id == ids::RUNES).then(|| format!("卢恩已设为 {val}")),
            });
        }
    }

    pub fn set_float(&self, id: FeatureId, val: f32) {
        let mut seq_out = None;
        update_shared(&self.state, &self.version, |g| {
            if g.closing || g.restoring_save || (g.snap.ready() && !g.snap.is_feature_available(id))
            {
                return false;
            }
            if memory::configurable(id) {
                g.snap.memory.set(id, val);
                if !g.snap.ready() {
                    return true;
                }
            } else if !g.snap.ready() {
                return false;
            }
            let seq = g.pending.alloc_seq();
            seq_out = Some(seq);
            match id {
                ids::PLAYER_SPEED => {
                    let next = if val.is_finite() {
                        val.clamp(0.5, 4.0)
                    } else {
                        1.0
                    };
                    g.pending.player_speed = Some((next, seq));
                    g.snap.telemetry.player_speed = next;
                }
                ids::BUFF_DURATION_MULT => {
                    let next = if !val.is_finite() {
                        1.0
                    } else if val <= 0.01 {
                        0.0
                    } else {
                        val.clamp(1.0, 10.0)
                    };
                    g.pending.buff_duration_mult = Some((next, seq));
                    g.snap.telemetry.buff_duration_mult = next;
                }
                ids::OUTGOING_DAMAGE_MULT => {
                    let next = if val.is_finite() {
                        val.clamp(0.0, 100.0)
                    } else {
                        1.0
                    };
                    g.pending.damage_out_mult = Some((next, seq));
                    g.snap.telemetry.damage_out_mult = next;
                }
                ids::INCOMING_DAMAGE_MULT => {
                    let next = if val.is_finite() {
                        val.clamp(0.0, 100.0)
                    } else {
                        1.0
                    };
                    g.pending.damage_in_mult = Some((next, seq));
                    g.snap.telemetry.damage_in_mult = next;
                }
                ids::AUTO_PICKUP_RANGE => {
                    let next = if val.is_finite() {
                        val.clamp(1.0, 10.0)
                    } else {
                        2.0
                    };
                    g.pending.auto_pickup_range = Some((next, seq));
                    g.snap.telemetry.auto_pickup_range = next;
                }
                _ => return false,
            }
            true
        });
        if let Some(seq) = seq_out {
            let _ = self.tx.send(UiCommand::SetFeature {
                seq,
                id,
                value: FeatureValue::Float(val),
                toast_on_ok: None,
            });
        }
    }
    pub fn run_action(&self, cmd: ActionCommand) {
        self.send_action(cmd, None, false);
    }

    pub fn run_action_with_toast(&self, cmd: ActionCommand, toast: impl Into<String>) {
        self.send_action(cmd, Some(toast.into()), false);
    }

    pub fn challenge(&self, session: u64, boss: u32, rematch: bool, allow_locked_time: bool) {
        let mut seq = None;
        update_shared(&self.state, &self.version, |g| {
            if g.closing || g.restoring_save || g.snap.boss_busy {
                return false;
            }
            if !g.snap.can_challenge(session, boss, rematch) {
                g.snap.last_notice = Some("角色或战斗状态已变化，请刷新后重试".into());
                return true;
            }
            seq = Some(g.pending.alloc_seq());
            g.snap.boss_busy = true;
            true
        });
        if let Some(seq) = seq {
            let _ = self.tx.send(UiCommand::RunAction {
                seq,
                cmd: ActionCommand::BossChallenge { boss, rematch },
                night: allow_locked_time,
                toast_on_ok: None,
            });
        }
    }

    fn send_action(&self, cmd: ActionCommand, toast_on_ok: Option<String>, night: bool) {
        let mut seq_out = None;
        update_shared(&self.state, &self.version, |g| {
            if g.closing {
                return false;
            }
            if matches!(cmd, ActionCommand::RollbackAll) {
                g.snap.memory.clear(None);
                if !g.snap.connected {
                    set_toast_locked(g, "未连接游戏，无法确认还原结果".into());
                    return true;
                }
            } else if g.restoring_save || !g.snap.ready() {
                return false;
            }
            let seq = g.pending.alloc_seq();
            seq_out = Some(seq);
            if matches!(cmd, ActionCommand::RollbackAll) {
                g.pending.clear_all();
                g.pending.rollback_seq = Some(seq);
                g.snap.telemetry.active_toggles.clear();
                g.snap.telemetry.player_speed = 1.0;
                g.snap.telemetry.light_mode = 0;
                g.snap.telemetry.buff_duration_mult = 1.0;
                g.snap.telemetry.damage_out_mult = 1.0;
                g.snap.telemetry.damage_in_mult = 1.0;
                g.snap.telemetry.auto_pickup_range = 2.0;
                g.snap.telemetry.auto_pickup_mask = pickup_mask::DEFAULT;
                g.snap.telemetry.parry_display = er_protocol::parry_display::PRACTICE;
                return true;
            }
            false
        });
        if let Some(seq) = seq_out {
            let _ = self.tx.send(UiCommand::RunAction {
                seq,
                cmd,
                night,
                toast_on_ok,
            });
        }
    }
}
