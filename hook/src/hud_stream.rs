use crate::{modifiers, target};
use eldenring::cs::FieldInsHandle;
use er_hud_link::{Publisher, Request};
use er_protocol::TargetSnapshot;
use std::time::{Duration, Instant};

pub struct HudStream {
    publisher: Publisher,
    last_request: Option<Request>,
    handle: Option<FieldInsHandle>,
    last_sample: Option<Instant>,
    last: Option<(u64, TargetSnapshot)>,
}

fn due(changed: bool, locked: bool, elapsed: Option<Duration>, interval: Duration) -> bool {
    changed || (locked && elapsed.is_none_or(|age| age >= interval))
}

impl HudStream {
    pub fn new(publisher: Publisher) -> Self {
        Self {
            publisher,
            last_request: None,
            handle: None,
            last_sample: None,
            last: None,
        }
    }

    // FrameEnd only. No command queue lock, blocking IPC or allocation.
    pub fn tick(&mut self) {
        let Some(request) = self.publisher.request() else {
            if self.last_request.take().is_some() {
                self.handle = None;
                self.last = None;
                self.last_sample = None;
            }
            return;
        };
        let handle = target::locked_handle();
        let changed = self.last_request != Some(request) || handle != self.handle;
        if !changed && handle.is_none() {
            return;
        }
        let now = Instant::now();
        if !due(
            changed,
            handle.is_some(),
            self.last_sample.map(|t| now.duration_since(t)),
            Duration::from_millis(request.interval_ms()),
        ) {
            return;
        }
        #[cfg(feature = "hud-study")]
        if changed {
            target::study::new_segment();
        }
        self.last_request = Some(request);
        self.handle = handle;
        self.last_sample = Some(now);
        let next = handle.and_then(|_| {
            let session = modifiers::current_session_id();
            if session == 0 {
                return None;
            }
            target::sample_target(request.dynamic()).map(|snapshot| (session, snapshot))
        });
        if changed || self.last != next {
            match &next {
                Some((session, snap)) => self.publisher.publish(request, *session, Some(snap)),
                None => self.publisher.publish(request, 0, None),
            }
            self.last = next;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn transitions_bypass_refresh_limit_and_idle_stays_idle() {
        let interval = Duration::from_millis(50);
        assert!(!due(false, false, None, interval));
        assert!(due(true, true, Some(Duration::ZERO), interval));
        assert!(due(true, false, Some(Duration::ZERO), interval));
        assert!(!due(false, true, Some(Duration::from_millis(49)), interval));
        assert!(due(false, true, Some(interval), interval));
    }
}
