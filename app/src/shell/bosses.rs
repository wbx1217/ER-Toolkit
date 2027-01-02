use super::*;

impl AppShell {
    pub(super) fn select_boss_status_index(&mut self, index: usize, cx: &mut Context<Self>) {
        let status = match index {
            0 => BossStatusFilter::All,
            1 => BossStatusFilter::Defeated,
            2 => BossStatusFilter::Alive,
            _ => return,
        };
        self.boss_view.status = status;
        self.boss_view
            .rebuild_cache(&self.search_query, &self.snap.defeated_flags);
        cx.notify();
    }

    pub(super) fn select_boss_region_index(&mut self, index: usize, cx: &mut Context<Self>) {
        let region = if index == 0 {
            None
        } else {
            let Some(region) = BossRegion::ALL.get(index - 1).copied() else {
                return;
            };
            Some(region)
        };
        self.boss_view.region = region;
        self.boss_view
            .rebuild_cache(&self.search_query, &self.snap.defeated_flags);
        cx.notify();
    }

    pub(super) fn render_bosses_page(
        &mut self,
        main_w: f32,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let this_boss = cx.entity().clone();
        panels::bosses::render(
            &self.snap,
            &self.boss_view,
            &self.client,
            &self.boss_focus,
            main_w,
            p,
            move |upd, cx| {
                this_boss.update(cx, |shell, cx| {
                    match upd {
                        BossFilterUpdate::Status(st) => {
                            let index = match st {
                                BossStatusFilter::All => 0,
                                BossStatusFilter::Defeated => 1,
                                BossStatusFilter::Alive => 2,
                            };
                            shell.select_boss_status_index(index, cx);
                        }
                        BossFilterUpdate::Region(reg) => {
                            let index = reg
                                .and_then(|region| {
                                    BossRegion::ALL
                                        .iter()
                                        .position(|candidate| *candidate == region)
                                })
                                .map(|idx| idx + 1)
                                .unwrap_or(0);
                            shell.select_boss_region_index(index, cx);
                        }
                        BossFilterUpdate::ToggleRegionStrip => {
                            shell.boss_view.region_open = !shell.boss_view.region_open;
                        }
                        BossFilterUpdate::ToggleFavorite(id) => {
                            if !shell.boss_view.favorites.remove(&id) {
                                shell.boss_view.favorites.insert(id);
                            }
                            shell
                                .boss_view
                                .rebuild_cache(&shell.search_query, &shell.snap.defeated_flags);
                            shell.persist_config();
                        }
                        BossFilterUpdate::RequestNightRespawn(pending) => {
                            shell.modal_seq = shell.modal_seq.wrapping_add(1);
                            shell.pending_night_boss = Some(pending);
                        }
                    }
                    cx.notify();
                });
            },
        )
        .into_any_element()
    }
}
