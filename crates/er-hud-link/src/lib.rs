//! One frame-thread publisher, one desktop subscriber. No queued snapshots.
#![cfg(windows)]

use er_protocol::TargetSnapshot;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU64, Ordering::*},
};
use std::thread::JoinHandle;
use windows_sys::Win32::{
    Foundation::{ERROR_ALREADY_EXISTS, GetLastError, INVALID_HANDLE_VALUE, WAIT_OBJECT_0},
    System::{Memory::*, Threading::*},
};

const WORDS: usize = 40;
const BYTES: usize = WORDS * 8;
#[repr(C)]
#[derive(Default)]
struct Slot {
    request: AtomicU64,
    sequence: AtomicU64,
    payload: Payload,
}

#[repr(transparent)]
struct Payload([AtomicU64; WORDS]);
impl Default for Payload {
    fn default() -> Self {
        Self(std::array::from_fn(|_| AtomicU64::new(0)))
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Request(u64);
impl Request {
    pub fn interval_ms(self) -> u64 {
        (self.0 & 255).clamp(33, 67)
    }
    pub fn dynamic(self) -> bool {
        self.0 & 256 != 0
    }
}

impl Slot {
    fn configure(&self, interval: u64, dynamic: bool) {
        let flags = if interval == 0 {
            0
        } else {
            interval.clamp(33, 67) | (u64::from(dynamic) << 8)
        };
        let old = self.request.load(Acquire);
        if old & 511 != flags {
            self.request
                .store((old & !511).wrapping_add(512) | flags, Release);
        }
    }
    fn request(&self) -> Option<Request> {
        let raw = self.request.load(Acquire);
        (raw & 255 != 0).then_some(Request(raw))
    }
    fn write(&self, request: Request, session: u64, target: Option<&TargetSnapshot>) -> bool {
        let mut bytes = [0u8; BYTES];
        if postcard::to_slice(&(request.0, session, target), &mut bytes).is_err() {
            return false;
        }
        // Odd while publishing. Atomic words prevent data races even on an overlapping read.
        self.sequence.fetch_add(1, AcqRel);
        for (dst, src) in self.payload.0.iter().zip(bytes.as_chunks::<8>().0) {
            dst.store(u64::from_le_bytes(*src), Release);
        }
        self.sequence.fetch_add(1, Release);
        true
    }
    fn read(&self) -> Option<(u64, Option<TargetSnapshot>)> {
        let seq = self.sequence.load(Acquire);
        if seq == 0 || !seq.is_multiple_of(2) {
            return None;
        }
        let mut bytes = [0u8; BYTES];
        for (dst, src) in bytes.as_chunks_mut::<8>().0.iter_mut().zip(&self.payload.0) {
            *dst = src.load(Acquire).to_le_bytes();
        }
        // If superseded, the new publication also signals the auto-reset event.
        if self.sequence.load(Acquire) != seq {
            return None;
        }
        let ((request, session, target), _) =
            postcard::take_from_bytes::<(u64, u64, Option<TargetSnapshot>)>(&bytes).ok()?;
        (self.request()? == Request(request)).then_some((session, target))
    }
}

struct Mapping {
    _mapping: OwnedHandle,
    view: MEMORY_MAPPED_VIEW_ADDRESS,
    event: OwnedHandle,
}
// The entire page is atomic, page-aligned, and mapped until the last owner drops.
unsafe impl Send for Mapping {}
unsafe impl Sync for Mapping {}
impl Drop for Mapping {
    fn drop(&mut self) {
        unsafe {
            UnmapViewOfFile(self.view);
        }
    }
}
impl Mapping {
    fn open(pid: u32, create: bool) -> Option<Self> {
        let name = |suffix: &str| {
            format!(r"Local\ER-Toolkit.Hud.v1.{pid}.{suffix}")
                .encode_utf16()
                .chain([0])
                .collect::<Vec<_>>()
        };
        let map = name("data");
        let wake = name("event");
        let size = size_of::<Slot>();
        let access = FILE_MAP_READ | FILE_MAP_WRITE;
        // New pagefile mappings are zero-filled. Never reuse another publisher's objects.
        unsafe {
            let handle = if create {
                CreateFileMappingW(
                    INVALID_HANDLE_VALUE,
                    std::ptr::null(),
                    PAGE_READWRITE,
                    0,
                    size as u32,
                    map.as_ptr(),
                )
            } else {
                OpenFileMappingW(access, 0, map.as_ptr())
            };
            if handle.is_null() {
                return None;
            }
            let handle = OwnedHandle::from_raw_handle(handle);
            if create && GetLastError() == ERROR_ALREADY_EXISTS {
                return None;
            }
            let event = if create {
                CreateEventW(std::ptr::null(), 0, 0, wake.as_ptr())
            } else {
                OpenEventW(
                    SYNCHRONIZATION_SYNCHRONIZE | EVENT_MODIFY_STATE,
                    0,
                    wake.as_ptr(),
                )
            };
            if event.is_null() {
                return None;
            }
            let event = OwnedHandle::from_raw_handle(event);
            if create && GetLastError() == ERROR_ALREADY_EXISTS {
                return None;
            }
            let view = MapViewOfFile(handle.as_raw_handle(), access, 0, 0, size);
            if view.Value.is_null() {
                return None;
            }
            Some(Self {
                _mapping: handle,
                view,
                event,
            })
        }
    }
    fn slot(&self) -> &Slot {
        unsafe { &*self.view.Value.cast::<Slot>() }
    }
    fn wake(&self) {
        unsafe {
            SetEvent(self.event.as_raw_handle());
        }
    }
}

pub struct Publisher(Arc<Mapping>);
impl Publisher {
    pub fn create() -> Option<Self> {
        Mapping::open(std::process::id(), true)
            .map(Arc::new)
            .map(Self)
    }
    pub fn request(&self) -> Option<Request> {
        self.0.slot().request()
    }
    pub fn disconnect_handler(&self) -> impl Fn() + Send + 'static + use<> {
        let mapping = self.0.clone();
        move || mapping.slot().configure(0, false)
    }
    pub fn publish(&mut self, request: Request, session: u64, target: Option<&TargetSnapshot>) {
        if self.0.slot().write(request, session, target) {
            self.0.wake();
        }
    }
}

pub struct Subscription {
    mapping: Arc<Mapping>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}
impl Subscription {
    pub fn open(
        pid: u32,
        mut on_change: impl FnMut(u64, Option<TargetSnapshot>) + Send + 'static,
    ) -> Option<Self> {
        let mapping = Arc::new(Mapping::open(pid, false)?);
        let stop = Arc::new(AtomicBool::new(false));
        let reader = mapping.clone();
        let stopped = stop.clone();
        let worker = std::thread::Builder::new()
            .name("er-hud-events".into())
            .spawn(move || {
                while unsafe { WaitForSingleObject(reader.event.as_raw_handle(), INFINITE) }
                    == WAIT_OBJECT_0
                {
                    if stopped.load(Acquire) {
                        break;
                    }
                    if let Some((session, target)) = reader.slot().read() {
                        on_change(session, target);
                    }
                }
            })
            .ok()?;
        Some(Self {
            mapping,
            stop,
            worker: Some(worker),
        })
    }
    pub fn configure(&self, interval_ms: u64, dynamic: bool) {
        self.mapping.slot().configure(interval_ms, dynamic);
    }
}
impl Drop for Subscription {
    fn drop(&mut self) {
        self.configure(0, false);
        self.stop.store(true, Release);
        self.mapping.wake();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn real_mapping_wakes_and_rejects_previous_configuration() {
        let mut publisher = Publisher::create().unwrap();
        assert!(Publisher::create().is_none());
        let (tx, rx) = std::sync::mpsc::channel();
        let sub =
            Subscription::open(std::process::id(), move |s, t| tx.send((s, t)).unwrap()).unwrap();
        assert_eq!(publisher.request(), None);
        sub.configure(50, true);
        let req = publisher.request().unwrap();
        let t = TargetSnapshot {
            hp: i32::MAX,
            max_hp: i32::MAX,
            fp: i32::MAX,
            max_fp: i32::MAX,
            stamina: i32::MAX,
            max_stamina: i32::MAX,
            stagger: 5.,
            max_stagger: 10.,
            stagger_recover_time: 2.,
            damage_mults: [0.8; 8],
            base_damage_mults: [1.; 8],
            status_cur: [i32::MAX; 7],
            status_max: [i32::MAX; 7],
            status_immune: [true; 7],
            is_common_enemy: true,
        };
        let timeout = std::time::Duration::from_secs(2);
        publisher.publish(req, u64::MAX, Some(&t));
        assert_eq!(rx.recv_timeout(timeout).unwrap(), (u64::MAX, Some(t)));
        sub.configure(33, false);
        assert_eq!(publisher.0.slot().read(), None);
        publisher.publish(publisher.request().unwrap(), 0, None);
        assert_eq!(rx.recv_timeout(timeout).unwrap(), (0, None));
        drop(sub);
        assert_eq!(publisher.request(), None);
    }
}
