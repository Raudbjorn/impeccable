//! JS: live/source-lock.mjs. Per-source-file lock under
//! `<live>/locks/<sha256(abs)[:24]>.lock`.
//!
//! Exclusion is an OS-level advisory lock (`std::fs::File::try_lock`, backed
//! by `flock` on Unix / `LockFileEx` on Windows) on the lock file's fd, not
//! the JS original's read-pid-then-unlink scheme.
//! That scheme had a real TOCTOU race: two contenders could both read the same
//! dead-owner record, and the loser's unconditional `unlink`-by-path could
//! delete the *winner's* freshly created live lock, letting both proceed into
//! the critical section at once. An advisory lock is arbitrated atomically by
//! the kernel and is released automatically when the holder's process dies or
//! closes the fd — exactly the "dead owner" cleanup this was hand-rolling,
//! done correctly. The JSON payload (`owner`/`token`/`pid`/`at`/`file`) is
//! still written into the file for diagnostics; it no longer participates in
//! deciding who holds the lock.

use crate::paths::live_dir;
use crate::util::{jsp, now_ms, sha256_hex, Env};
use serde_json::json;
use std::fs::TryLockError;
use std::io::{Seek, SeekFrom, Write};

/// A thrown lock error: `source_locked` (`code: 'SOURCE_LOCKED'`) on
/// contention, or the message of the fs error the JS would have rethrown.
#[derive(Debug)]
pub struct SourceLocked {
    pub message: String,
}

/// JS: sourceLockPath(file, cwd)
pub fn source_lock_path(file: &str, cwd: &str, env: &Env) -> String {
    let digest = sha256_hex(&jsp::resolve(cwd, &[file]));
    jsp::join(&[
        &live_dir(cwd, env),
        "locks",
        &format!("{}.lock", &digest[..24]),
    ])
}

fn random_uuid() -> String {
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let mut x = (t as u64) ^ ((std::process::id() as u64) << 32) ^ 0x9E37_79B9_7F4A_7C15;
    let mut words = [0u64; 2];
    for w in words.iter_mut() {
        x ^= x >> 33;
        x = x.wrapping_mul(0xff51_afd7_ed55_8ccd);
        x ^= x >> 33;
        x = x.wrapping_mul(0xc4ce_b9fe_1a85_ec53);
        x ^= x >> 33;
        *w = x;
        x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    }
    let hi = words[0];
    let lo = words[1];
    format!(
        "{:08x}-{:04x}-4{:03x}-{:04x}-{:012x}",
        (hi >> 32) as u32,
        ((hi >> 16) & 0xffff) as u16,
        (hi & 0xfff) as u16,
        (((lo >> 48) & 0x3fff) | 0x8000) as u16,
        lo & 0xffff_ffff_ffff
    )
}

/// JS: withSourceLockSync(file, owner, fn, { cwd, waitMs, retryMs }).
///
/// The JS acquired by `open(..., 'wx')` (fails if the path exists) and treated
/// a dead owner as license to unlink-and-retry. Here every caller opens (or
/// creates) the *same* file and races to `flock` it; the kernel picks exactly
/// one winner per attempt, and a winner whose process later dies releases the
/// lock automatically, so there is no separate "is the owner dead" check to
/// get wrong.
pub fn with_source_lock<T>(
    file: &str,
    owner: &str,
    cwd: &str,
    env: &Env,
    wait_ms: f64,
    f: impl FnOnce() -> T,
) -> Result<T, SourceLocked> {
    let retry_ms: f64 = 5.0;
    let lock_path = source_lock_path(file, cwd, env);
    if let Some(parent) = std::path::Path::new(&lock_path).parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let deadline = now_ms() + wait_ms.max(0.0);
    let token = random_uuid();

    let mut fd = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .open(&lock_path)
        .map_err(|e| SourceLocked {
            message: e.to_string(),
        })?;

    loop {
        match fd.try_lock() {
            Ok(()) => break,
            Err(TryLockError::WouldBlock) => {
                if now_ms() >= deadline {
                    return Err(SourceLocked {
                        message: "source_locked".to_string(),
                    });
                }
                let remaining = deadline - now_ms();
                let sleep = retry_ms.min(remaining).max(1.0);
                std::thread::sleep(std::time::Duration::from_millis(sleep as u64));
            }
            Err(TryLockError::Error(e)) => {
                return Err(SourceLocked {
                    message: e.to_string(),
                });
            }
        }
    }

    // Held. Stamp the diagnostic payload (owner/token/pid/at/file) for anyone
    // inspecting the lock file by hand; nothing reads it back to decide
    // ownership anymore.
    let payload = json!({
        "owner": owner,
        "token": token,
        "pid": std::process::id(),
        "at": now_ms() as i64,
        "file": jsp::resolve(cwd, &[file]),
    });
    let _ = fd.set_len(0);
    let _ = fd.seek(SeekFrom::Start(0));
    let _ = fd.write_all(format!("{}\n", payload).as_bytes());
    let _ = fd.flush();

    let out = f();
    let _ = fd.unlock();
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::Arc;

    struct Tmp(std::path::PathBuf);
    impl Tmp {
        fn new() -> Tmp {
            let base = std::env::temp_dir().join(format!(
                "impeccable-source-lock-{}-{:?}",
                std::process::id(),
                std::thread::current().id()
            ));
            let _ = std::fs::remove_dir_all(&base);
            std::fs::create_dir_all(&base).unwrap();
            Tmp(std::fs::canonicalize(&base).unwrap())
        }
        fn path(&self) -> String {
            self.0.to_string_lossy().into_owned()
        }
    }
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Regression for the TOCTOU race in the old read-pid-then-unlink scheme:
    /// seed a lock file stamped with a pid that can't possibly be alive, then
    /// race real threads for the same source file. Every thread that gets in
    /// must have the critical section to itself (an `AtomicBool` toggled at
    /// entry and checked-then-cleared at exit catches any overlap), and the
    /// dead pid in the seed file must never block a legitimate acquisition.
    #[test]
    fn concurrent_callers_never_overlap_even_with_a_dead_owner_seed() {
        let tmp = Tmp::new();
        let cwd = tmp.path();
        let env: Env = HashMap::new();

        // Seed a lock file that *looks* like it's held by a long-dead process,
        // matching the shape the old JS/pre-fix Rust code inspected. The new
        // implementation must not even look at this content to decide
        // ownership — only the flock state on the fd matters.
        let lock_path = source_lock_path("file.html", &cwd, &env);
        std::fs::create_dir_all(std::path::Path::new(&lock_path).parent().unwrap()).unwrap();
        std::fs::write(
            &lock_path,
            r#"{"owner":"stale","token":"dead","pid":999999999,"at":0,"file":"file.html"}"#,
        )
        .unwrap();

        let in_critical_section = Arc::new(AtomicBool::new(false));
        let overlap_detected = Arc::new(AtomicBool::new(false));
        let successes = Arc::new(AtomicUsize::new(0));

        let handles: Vec<_> = (0..8)
            .map(|i| {
                let cwd = cwd.clone();
                let env = env.clone();
                let in_cs = Arc::clone(&in_critical_section);
                let overlap = Arc::clone(&overlap_detected);
                let ok = Arc::clone(&successes);
                std::thread::spawn(move || {
                    let result = with_source_lock(
                        "file.html",
                        &format!("thread-{i}"),
                        &cwd,
                        &env,
                        2000.0,
                        || {
                            if in_cs.swap(true, Ordering::SeqCst) {
                                overlap.store(true, Ordering::SeqCst);
                            }
                            std::thread::sleep(std::time::Duration::from_millis(10));
                            in_cs.store(false, Ordering::SeqCst);
                        },
                    );
                    if result.is_ok() {
                        ok.fetch_add(1, Ordering::SeqCst);
                    }
                })
            })
            .collect();

        for h in handles {
            h.join().unwrap();
        }

        assert!(
            !overlap_detected.load(Ordering::SeqCst),
            "two callers ran the critical section concurrently"
        );
        assert_eq!(
            successes.load(Ordering::SeqCst),
            8,
            "every caller should eventually acquire the lock within the wait budget"
        );
    }

    #[test]
    fn contention_past_wait_ms_returns_source_locked() {
        let tmp = Tmp::new();
        let cwd = tmp.path();
        let env: Env = HashMap::new();

        let holder_ready = Arc::new(AtomicBool::new(false));
        let release = Arc::new(AtomicBool::new(false));
        let holder_ready2 = Arc::clone(&holder_ready);
        let release2 = Arc::clone(&release);
        let cwd2 = cwd.clone();
        let env2 = env.clone();
        let holder = std::thread::spawn(move || {
            let _ = with_source_lock("file.html", "holder", &cwd2, &env2, 2000.0, || {
                holder_ready2.store(true, Ordering::SeqCst);
                while !release2.load(Ordering::SeqCst) {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
            });
        });

        while !holder_ready.load(Ordering::SeqCst) {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }

        let result = with_source_lock("file.html", "contender", &cwd, &env, 50.0, || {});
        assert!(result.is_err());
        assert_eq!(result.err().unwrap().message, "source_locked");

        release.store(true, Ordering::SeqCst);
        holder.join().unwrap();
    }
}
