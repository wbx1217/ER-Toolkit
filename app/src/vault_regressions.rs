use gracevault_core::{
    clock::FakeClock,
    service::{
        AppService, ProfileKey, ServiceConfig, validate_vault_dir_change,
    },
};
use std::{
    fs,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

const SID: &str = "76561198330954970";
const OTHER: &str = "76561198330954971";
const FILE: &str = "ER0000.sl2";
#[test]
fn import_adds_a_numbered_backup_without_touching_live_save() {
    let case = Case::new();
    case.write(7);
    let live = fs::read(case.live()).unwrap();
    let svc = case.open("a");
    let key = ProfileKey::new(SID, FILE);
    let path = case.root.join("example.sl2");
    let mut bytes = vec![0u8; 0x1ba03d0];
    bytes[..4].copy_from_slice(b"BND4");
    let offset = 0x19003a0usize;
    bytes[0x190..0x194].copy_from_slice(&(offset as u32).to_le_bytes());
    bytes[offset + 0x1964] = 1;
    let summary = offset + 0x196e;
    bytes[summary] = b'A';
    bytes[summary + 0x22] = 50;
    assert!(crate::save_import::validate(&bytes,&key).is_err());
    bytes[0x310]=1;
    let mut start=0x300usize;
    for i in 0..12 {
        let size=match i{10=>0x60010,11=>0x240020,_=>0x280010};
        let desc=0x40+0x20*i;
        bytes[desc+8..desc+16].copy_from_slice(&(size as u64).to_le_bytes());
        bytes[desc+16..desc+20].copy_from_slice(&(start as u32).to_le_bytes());
        let hash=crate::save_import::digest(&bytes[start+16..start+size]).unwrap();
        bytes[start..start+16].copy_from_slice(&hash);
        start+=size;
    }
    bytes[offset+40..offset+48].copy_from_slice(&SID.parse::<u64>().unwrap().to_le_bytes());
    for account in [OTHER, SID] {
        bytes[offset + 20..offset + 28].copy_from_slice(&account.parse::<u64>().unwrap().to_le_bytes());
        let hash=crate::save_import::digest(&bytes[offset+16..offset+0x60010]).unwrap();
        bytes[offset..offset+16].copy_from_slice(&hash);
        fs::write(&path, &bytes).unwrap();
        let result = crate::save_import::import(&svc, &key, &path);
        if account == OTHER {
            assert!(result.is_err());
            assert!(svc.snapshot_data(&key).unwrap().active.is_empty());
        } else {
            let id = result.unwrap();
            crate::save_import::verify_restore(&svc,&key,id).unwrap();
            bytes[0x351]^=1;
            assert!(crate::save_import::validate(&bytes,&key).is_err());
            bytes[0x351]^=1;
            assert_eq!(svc.snapshot_data(&key).unwrap().active[0].id, id);
            assert_eq!(svc.get_snapshot(id).unwrap().category, "manual");
        }
        assert_eq!(fs::read(case.live()).unwrap(), live);
        assert_eq!(fs::read(&path).unwrap(), bytes);
    }
}
static SEQ: AtomicUsize = AtomicUsize::new(0);
struct Case {
    root: PathBuf,
    saves: PathBuf,
    clock: Arc<FakeClock>,
}

impl Case {
    fn new() -> Self {
        let parent = std::env::temp_dir();
        let root = parent.join(format!(
            "er-review-{}-{}-{}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::SeqCst),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        let saves = root.join("saves");
        fs::create_dir_all(saves.join(SID)).unwrap();
        Self {
            root,
            saves,
            clock: Arc::new(FakeClock::new(2000000000)),
        }
    }
    fn live(&self) -> PathBuf {
        self.saves.join(SID).join(FILE)
    }
    fn write(&self, n: u8) {
        fs::write(self.live(), vec![n; 1048576]).unwrap();
        self.clock.advance(10);
    }
    fn config(&self, dir: &str) -> ServiceConfig {
        ServiceConfig::sandbox_structured(self.root.join(dir), &self.saves)
    }
    fn open(&self, dir: &str) -> AppService {
        AppService::open_with_clock(self.config(dir), self.clock.clone()).unwrap()
    }
    fn blobs(&self, bucket: &str) -> Vec<PathBuf> {
        fs::read_dir(self.root.join("a/snapshots").join(bucket))
            .unwrap()
            .map(|p| p.unwrap().path())
            .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("zst"))
            .collect()
    }
}
impl Drop for Case {
    fn drop(&mut self) {
        if self.root.parent() == Some(std::env::temp_dir().as_path())
            && self
                .root
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("er-review-")
        {
            let _ = fs::remove_dir_all(&self.root);
        }
    }
}
fn key() -> ProfileKey {
    ProfileKey::new(SID, FILE)
}
#[test]
fn manual_thumbnail_roundtrip() {
    let c = Case::new();
    c.write(1);
    let a = c.open("a");
    let jpeg = crate::desktop::thumbnail::encode_thumbnail(&[0, 0, 255, 255, 255, 0, 0, 255], 2, 1).unwrap();
    let saved = a.save_current_with_thumbnail(&key(), true, Some(&jpeg)).unwrap().snapshot;
    assert!(saved.has_thumb);
    assert_eq!(a.thumbnail_bytes(saved.id).unwrap(), Some(jpeg));
}

#[test]
fn empty_recycle_checks_exact_set_and_preserves_undo() {
    let c = Case::new();
    c.write(1);
    let a = c.open("a");
    let original = a.save_current(&key(), false).unwrap().snapshot.id;
    c.write(2);
    let first = a.save_current(&key(), false).unwrap().snapshot.id;
    c.write(3);
    let second = a.save_current(&key(), false).unwrap().snapshot.id;
    c.write(4);
    let rp = a.restore(&key(), original, None).unwrap().new_restore_point.unwrap();
    a.delete_snapshot(first).unwrap();
    a.delete_snapshot(second).unwrap();
    let purge = |ids: &[i64]| crate::shell::purge_confirmed_history(&a, &key(), ids);
    assert!(purge(&[first]).is_err());
    assert!(purge(&[first, second, rp.id]).is_err());
    assert_eq!(a.snapshot_data(&key()).unwrap().deleted.len(), 2);
    purge(&[first, second]).unwrap();
    let data = a.snapshot_data(&key()).unwrap();
    assert!(data.deleted.is_empty());
    assert_eq!(data.restore_point.unwrap().id, rp.id);
    assert_eq!(data.active[0].id, original);
    a.undo_restore(&key(), rp.id, None).unwrap();
    assert_eq!(fs::read(c.live()).unwrap(), vec![4; 1048576]);
}

#[test]
fn healthy_roundtrip_control() {
    let c = Case::new();
    c.write(1);
    let a = c.open("a");
    let id = a.save_current(&key(), false).unwrap().snapshot.id;
    c.write(2);
    let rp = a
        .restore(&key(), id, None)
        .unwrap()
        .new_restore_point
        .unwrap();
    assert_eq!(fs::read(c.live()).unwrap(), vec![1; 1048576]);
    a.undo_restore(&key(), rp.id, None).unwrap();
    assert_eq!(fs::read(c.live()).unwrap(), vec![2; 1048576]);
}
#[test]
fn damaged_blob_must_not_become_only_undo_copy() {
    let c = Case::new();
    c.write(1);
    let a = c.open("a");
    let id = a.save_current(&key(), false).unwrap().snapshot.id;
    c.write(2);
    let current = a.save_current(&key(), false).unwrap().snapshot;
    let file = c
        .blobs("manual")
        .into_iter()
        .find(|p| {
            p.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with(&current.raw_hash[..16])
        })
        .unwrap();
    fs::write(file, b"damaged").unwrap();
    if let Ok(out) = a.restore(&key(), id, None) {
        let rp = out.new_restore_point.unwrap();
        a.undo_restore(&key(), rp.id, None)
            .expect("restore succeeded but undo failed");
    }
    assert_eq!(fs::read(c.live()).unwrap(), vec![2; 1048576]);
}
#[test]
fn unrelated_files_survive_open() {
    let c = Case::new();
    let p = c.root.join("a/unrelated.tmp");
    fs::create_dir(p.parent().unwrap()).unwrap();
    fs::write(&p, b"user").unwrap();
    let _svc = c.open("a");
    assert!(p.exists(), "unrelated.tmp disappeared");
}
#[test]
fn startup_rejects_overlap_before_creating_files() {
    let c = Case::new();
    let nested = c.saves.join("nested");
    assert!(validate_vault_dir_change(&nested, &c.saves).is_err());
    let opened = AppService::open(ServiceConfig::sandbox_structured(&nested, &c.saves));
    assert!(
        opened.is_err() && !nested.exists(),
        "direct open accepted nested vault"
    );
}
#[test]
fn previous_generation_recovery_preserves_newer_payload() {
    let c = Case::new();
    c.write(1);
    let a = c.open("a");
    a.save_current(&key(), false).unwrap();
    c.write(2);
    a.save_current(&key(), false).unwrap();
    drop(a);
    let before = c.blobs("manual");
    assert_eq!(before.len(), 2);
    for name in ["vault.db", "vault.db.bak"] {
        fs::write(c.root.join("a/metadata").join(name), b"broken").unwrap();
    }
    drop(c.open("a"));
    let a = c.open("a");
    assert!(
        before.iter().all(|p| p.is_file()),
        "{} files left. {:?}",
        c.blobs("manual").len(),
        a.take_warnings()
    );
}
#[test]
fn stale_preview_must_not_replace_other_vault_preview() {
    let c = Case::new();
    c.write(1);
    let mut a = gracevault_model::AppModel::open(c.config("a"), c.clock.clone()).unwrap();
    let first = a.service().save_current(&key(), false).unwrap().snapshot;
    a.reload();
    let job = a.begin_restore_preview(first.id).unwrap();
    let res = a.service().preview_restore(&key(), first.id).unwrap();
    c.write(2);
    let mut b = gracevault_model::AppModel::open(c.config("b"), c.clock.clone()).unwrap();
    let second = b.service().save_current(&key(), false).unwrap().snapshot;
    b.reload();
    assert_eq!(first.id, second.id);
    assert_ne!(first.raw_hash, second.raw_hash);
    let current = b.begin_restore_preview(second.id).unwrap();
    assert!(!b.finish_restore_preview(job, Ok(res)));
    let fresh = b.service().preview_restore(&key(), second.id).unwrap();
    assert!(b.finish_restore_preview(current, Ok(fresh)));
    let confirm = b.begin_restore_confirm().unwrap();
    assert_eq!(confirm.target_record.unwrap().raw_hash, second.raw_hash);
}

struct ExternalWriteClock {
    armed: AtomicBool,
    live: PathBuf,
}
impl gracevault_core::clock::Clock for ExternalWriteClock {
    fn now_secs(&self) -> i64 {
        2_000_000_000
    }
    fn now_nanos(&self) -> i128 {
        if self.armed.swap(false, Ordering::SeqCst) {
            fs::write(&self.live, vec![3; 1048576]).unwrap();
        }
        2_000_000_000_000_000_000
    }
}
#[test]
fn external_write_during_restore_must_be_preserved() {
    let c = Case::new();
    c.write(1);
    let clock = Arc::new(ExternalWriteClock {
        armed: AtomicBool::new(false),
        live: c.live(),
    });
    let a = AppService::open_with_clock(c.config("a"), clock.clone()).unwrap();
    let id = a.save_current(&key(), false).unwrap().snapshot.id;
    c.write(2);
    let p = a.preview_restore(&key(), id).unwrap();
    let confirm = gracevault_core::service::RestoreConfirm {
        target_exists: p.target_exists,
        state_version: p.state_version,
    };
    clock.armed.store(true, Ordering::SeqCst);
    let out = a.restore(&key(), id, Some(&confirm));
    assert!(!clock.armed.load(Ordering::SeqCst), "injection did not run");
    if let Ok(result) = out {
        let rp = result.new_restore_point.unwrap();
        a.undo_restore(&key(), rp.id, None).unwrap();
    }
    assert_eq!(
        fs::read(c.live()).unwrap()[0],
        3,
        "progress written after stable read was lost"
    );
}
#[test]
fn newly_created_profile_needs_background_refresh() {
    let c = Case::new();
    let mut m = gracevault_model::AppModel::open(c.config("a"), c.clock.clone()).unwrap();
    assert!(m.active_key().is_none());
    c.write(1);
    assert!(m.service().active_profile().is_none());
    let profiles = m.service().refresh_profiles();
    let active = m.service().active_profile();
    m.apply_background_profiles(profiles, active);
    assert_eq!(m.active_key(), Some(key()));
}

#[test]
fn session_id_from_er_protocol_matches_save_metadata_picker() {
    let mut data = vec![0u8; 0x1903000];
    data[0..4].copy_from_slice(b"BND4");
    let ud10_offset = 0x1000usize;
    let entry_10_desc = 0x40 + 10 * 0x20;
    data[entry_10_desc + 0x10..entry_10_desc + 0x14]
        .copy_from_slice(&(ud10_offset as u32).to_le_bytes());

    let write_slot = |buf: &mut [u8], slot: usize, name: &str, level: u32, secs: u32| {
        buf[ud10_offset + 0x1964 + slot] = 1;
        let base = ud10_offset + 0x196E + slot * 0x24C;
        let encoded: Vec<u8> = name.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
        buf[base..base + encoded.len()].copy_from_slice(&encoded);
        buf[base + 0x22..base + 0x26].copy_from_slice(&level.to_le_bytes());
        buf[base + 0x26..base + 0x2A].copy_from_slice(&secs.to_le_bytes());
    };

    write_slot(&mut data, 0, "Veteran", 180, 300_000);
    write_slot(&mut data, 2, "NewHero", 15, 2_400);

    let mut name_u16 = [0u16; 17];
    for (i, unit) in "NewHero".encode_utf16().enumerate() {
        name_u16[i] = unit;
    }
    let sid = er_protocol::hash_session(2, &name_u16);
    let meta = gracevault_core::elden::parse_sl2_metadata_for_session(&data, Some(sid));
    assert_eq!(meta.char_name.as_deref(), Some("NewHero"));
    assert_eq!(meta.char_level, Some(15));
    assert_eq!(meta.playtime_secs, Some(2_400));
}
