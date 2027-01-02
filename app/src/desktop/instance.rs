use std::thread::JoinHandle;
use std::time::Duration;

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, SetLastError,
    WAIT_OBJECT_0,
};
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateMutexW, EVENT_MODIFY_STATE, INFINITE, OpenEventW, SetEvent,
    WaitForMultipleObjects,
};

use super::{DesktopEvent, DesktopEventSender};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstanceNames {
    pub mutex: String,
    pub wake_event: String,
}

pub fn default_instance_names() -> InstanceNames {
    InstanceNames {
        mutex: r"Local\ER-Toolkit.SingleInstance.v1".to_string(),
        wake_event: r"Local\ER-Toolkit.SecondLaunch.v1".to_string(),
    }
}

pub enum InstanceAcquire {
    Owner(InstanceGuard),
    Duplicate,
}

pub struct InstanceGuard {
    mutex: isize,
    wake_event: isize,
    stop_event: isize,
    waiter: Option<JoinHandle<()>>,
    #[cfg(test)]
    active: bool,
}

impl InstanceGuard {
    #[cfg(test)]
    pub fn is_owner(&self) -> bool {
        self.active
    }

    fn degraded() -> Self {
        Self {
            mutex: 0,
            wake_event: 0,
            stop_event: 0,
            waiter: None,
            #[cfg(test)]
            active: false,
        }
    }
}

impl Drop for InstanceGuard {
    fn drop(&mut self) {
        if self.stop_event != 0 {
            unsafe {
                SetEvent(self.stop_event as HANDLE);
            }
            if let Some(handle) = self.waiter.take() {
                let _ = handle.join();
            }
        }
        unsafe {
            if self.wake_event != 0 {
                CloseHandle(self.wake_event as HANDLE);
            }
            if self.stop_event != 0 {
                CloseHandle(self.stop_event as HANDLE);
            }
            if self.mutex != 0 {
                CloseHandle(self.mutex as HANDLE);
            }
        }
        self.wake_event = 0;
        self.stop_event = 0;
        self.mutex = 0;
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn acquire_or_wake(tx: &DesktopEventSender) -> InstanceAcquire {
    acquire_or_wake_named(default_instance_names(), tx)
}

pub fn acquire_or_wake_named(names: InstanceNames, tx: &DesktopEventSender) -> InstanceAcquire {
    let mutex_w = wide(&names.mutex);
    unsafe { SetLastError(0) };
    let mutex = unsafe { CreateMutexW(std::ptr::null(), 0, mutex_w.as_ptr()) };
    if mutex.is_null() {
        let err = unsafe { GetLastError() };
        if err == ERROR_ACCESS_DENIED {
            signal_existing_owner(&names.wake_event);
            return InstanceAcquire::Duplicate;
        }
        return InstanceAcquire::Owner(InstanceGuard::degraded());
    }

    let err = unsafe { GetLastError() };
    if err == ERROR_ALREADY_EXISTS {
        unsafe { CloseHandle(mutex) };
        signal_existing_owner(&names.wake_event);
        return InstanceAcquire::Duplicate;
    }

    let wake_w = wide(&names.wake_event);
    let wake_event = unsafe { CreateEventW(std::ptr::null(), 0, 0, wake_w.as_ptr()) };
    let stop_event = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) };
    if wake_event.is_null() || stop_event.is_null() {
        unsafe {
            if !wake_event.is_null() {
                CloseHandle(wake_event);
            }
            if !stop_event.is_null() {
                CloseHandle(stop_event);
            }
        }
        return InstanceAcquire::Owner(InstanceGuard {
            mutex: mutex as isize,
            wake_event: 0,
            stop_event: 0,
            waiter: None,
            #[cfg(test)]
            active: true,
        });
    }

    let wake_raw = wake_event as isize;
    let stop_raw = stop_event as isize;
    let tx_wait = tx.clone();
    let waiter = std::thread::Builder::new()
        .name("er-instance-wake".into())
        .spawn(move || {
            let handles = [wake_raw as HANDLE, stop_raw as HANDLE];
            loop {
                let res = unsafe { WaitForMultipleObjects(2, handles.as_ptr(), 0, INFINITE) };
                if res == WAIT_OBJECT_0 {
                    let _ = tx_wait.send(DesktopEvent::SecondInstance);
                } else {
                    break;
                }
            }
        })
        .ok();

    InstanceAcquire::Owner(InstanceGuard {
        mutex: mutex as isize,
        wake_event: wake_raw,
        stop_event: stop_raw,
        waiter,
        #[cfg(test)]
        active: true,
    })
}

fn signal_existing_owner(wake_event_name: &str) {
    let wake_w = wide(wake_event_name);
    for _ in 0..8 {
        let ev = unsafe { OpenEventW(EVENT_MODIFY_STATE, 0, wake_w.as_ptr()) };
        if !ev.is_null() {
            unsafe {
                SetEvent(ev);
                CloseHandle(ev);
            }
            return;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static SEQ: AtomicU64 = AtomicU64::new(0);

    fn unique_names(tag: &str) -> InstanceNames {
        let id = SEQ.fetch_add(1, Ordering::SeqCst);
        let pid = std::process::id();
        InstanceNames {
            mutex: format!(r"Local\ER-Toolkit.Test.{tag}.{pid}.{id}.Mutex"),
            wake_event: format!(r"Local\ER-Toolkit.Test.{tag}.{pid}.{id}.Wake"),
        }
    }

    #[test]
    fn owner_wakes_on_duplicate_and_releases_on_drop() {
        let names = unique_names("wake");
        let (tx1, rx1) = super::super::channel();
        let (tx2, _rx2) = super::super::channel();

        let guard = match acquire_or_wake_named(names.clone(), &tx1) {
            InstanceAcquire::Owner(g) => g,
            InstanceAcquire::Duplicate => panic!("first instance must be owner"),
        };
        assert!(guard.is_owner());

        assert!(matches!(
            acquire_or_wake_named(names.clone(), &tx2),
            InstanceAcquire::Duplicate
        ));
        let ev = rx1.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(ev, DesktopEvent::SecondInstance);

        drop(guard);

        let guard2 = match acquire_or_wake_named(names, &tx2) {
            InstanceAcquire::Owner(g) => g,
            InstanceAcquire::Duplicate => panic!("dropped owner must release mutex"),
        };
        assert!(guard2.is_owner());
    }
}
