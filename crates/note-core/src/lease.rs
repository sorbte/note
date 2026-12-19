use std::fs;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use ulid::Ulid;

use crate::error::{CoreError, Result, io_context};
use crate::model::WriteContext;
use crate::platform;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeaseGrant {
    pub id: String,
    pub token: String,
    pub holder: String,
    pub fencing: u64,
    pub acquired_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    pub ttl_seconds: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeaseRelease {
    pub id: String,
    pub released: bool,
    pub fencing: u64,
}

/// Public lease summary shown by `note_read`/GUI/doctor; never contains the token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeaseSummary {
    pub id: String,
    pub holder: String,
    pub fencing: u64,
    pub acquired_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    pub ttl_seconds: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidationReport {
    pub invalidated: bool,
    /// True when the lease record file could not be replaced and a separate
    /// revocation marker was written instead. Writers consult the marker
    /// before the record, so old tokens fail closed either way.
    pub marker_used: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct LeaseRecord {
    pub id: String,
    pub fencing: u64,
    pub active: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    #[serde(default)]
    pub holder: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acquired_at: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub ttl_seconds: u64,
}

impl LeaseRecord {
    fn new(id: &str) -> Self {
        Self {
            id: id.to_string(),
            fencing: 0,
            active: false,
            token: None,
            holder: String::new(),
            acquired_at: None,
            expires_at: None,
            ttl_seconds: 0,
        }
    }
}

fn validate_lease_id(id: &str) -> Result<()> {
    id.parse::<Ulid>()
        .map(|_| ())
        .map_err(|_| CoreError::invalid_input("lease id must be a valid note ULID"))
}

pub fn leases_dir(vault_root: &Path) -> PathBuf {
    vault_root.join(".note").join("leases")
}

pub fn lease_path(vault_root: &Path, id: &str) -> Result<PathBuf> {
    validate_lease_id(id)?;
    Ok(leases_dir(vault_root).join(format!("{id}.json")))
}

/// Fail-closed marker used when the lease record itself is busy/unwritable
/// (for example, held open with incompatible sharing).
pub fn revocation_marker_path(vault_root: &Path, id: &str) -> Result<PathBuf> {
    validate_lease_id(id)?;
    Ok(leases_dir(vault_root).join(format!("{id}.revoked")))
}

fn is_revoked(vault_root: &Path, id: &str) -> bool {
    revocation_marker_path(vault_root, id)
        .map(|path| path.exists())
        .unwrap_or(false)
}

pub(crate) fn load_record(vault_root: &Path, id: &str) -> Result<LeaseRecord> {
    let path = lease_path(vault_root, id)?;
    match fs::read(&path) {
        Ok(bytes) => serde_json::from_slice::<LeaseRecord>(&bytes).map_err(|_| {
            CoreError::internal(
                "lease record is corrupt; remove it only after checking active writers",
            )
        }),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(LeaseRecord::new(id)),
        Err(err) => Err(io_context("failed to read lease record", err)),
    }
}

fn save_record(vault_root: &Path, record: &LeaseRecord) -> Result<()> {
    let path = lease_path(vault_root, &record.id)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|err| io_context("failed to create leases dir", err))?;
    }
    let bytes = serde_json::to_vec_pretty(record)
        .map_err(|err| CoreError::internal(format!("failed to encode lease: {err}")))?;
    platform::atomic_replace(&path, &bytes)
        .map_err(|err| io_context("failed to write lease record", err))?;
    Ok(())
}

fn is_effective(record: &LeaseRecord, now: DateTime<Utc>) -> bool {
    record.active
        && record.token.is_some()
        && record.expires_at.is_some_and(|expires_at| now < expires_at)
}

fn summary_from_record(record: &LeaseRecord) -> Option<LeaseSummary> {
    Some(LeaseSummary {
        id: record.id.clone(),
        holder: record.holder.clone(),
        fencing: record.fencing,
        acquired_at: record.acquired_at?,
        expires_at: record.expires_at?,
        ttl_seconds: record.ttl_seconds,
    })
}

/// Active, non-expired lease summary without token. Expired leases are
/// evaluated lazily against `now` and simply disappear.
pub fn active_summary(
    vault_root: &Path,
    id: &str,
    now: DateTime<Utc>,
) -> Result<Option<LeaseSummary>> {
    // Lease records only exist beneath this directory. Avoid two filesystem
    // probes (revocation marker + record) for every note in a vault that has
    // never used leases, which is the common read/list path. Only a confirmed
    // NotFound is a safe shortcut: permission errors or a file at the leases
    // path must still surface through the normal checks below.
    match fs::metadata(leases_dir(vault_root)) {
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        _ => {}
    }
    if is_revoked(vault_root, id) {
        return Ok(None);
    }
    let record = load_record(vault_root, id)?;
    if !is_effective(&record, now) {
        return Ok(None);
    }
    Ok(summary_from_record(&record))
}

pub fn all_active_summaries(vault_root: &Path, now: DateTime<Utc>) -> Result<Vec<LeaseSummary>> {
    let dir = leases_dir(vault_root);
    let entries = match fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(io_context("failed to list leases", err)),
    };
    let mut result = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|err| io_context("failed to list leases", err))?;
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
            continue;
        }
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(_) => continue,
        };
        let Ok(record) = serde_json::from_slice::<LeaseRecord>(&bytes) else {
            continue;
        };
        if is_revoked(vault_root, &record.id) {
            continue;
        }
        if is_effective(&record, now)
            && let Some(summary) = summary_from_record(&record)
        {
            result.push(summary);
        }
    }
    result.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(result)
}

fn compute_expiry(now: DateTime<Utc>, ttl_seconds: u64) -> Result<DateTime<Utc>> {
    if ttl_seconds == 0 {
        return Err(CoreError::invalid_input(
            "ttl_seconds must be greater than zero",
        ));
    }
    let ttl = i64::try_from(ttl_seconds)
        .map_err(|_| CoreError::invalid_input("ttl_seconds is too large"))?;
    now.checked_add_signed(Duration::seconds(ttl))
        .ok_or_else(|| CoreError::invalid_input("ttl_seconds is too large"))
}

/// Acquire or replace an expired/released lease. Caller must hold the vault lock.
pub fn acquire_locked(
    vault_root: &Path,
    id: &str,
    ttl_seconds: Option<u64>,
    default_ttl_seconds: u64,
    now: DateTime<Utc>,
) -> Result<LeaseGrant> {
    validate_lease_id(id)?;
    let mut record = load_record(vault_root, id)?;
    let revoked = is_revoked(vault_root, id);
    if !revoked && is_effective(&record, now) {
        let expires_at = crate::clock::format_utc(record.expires_at.unwrap_or(now));
        return Err(CoreError::lease_held(expires_at));
    }
    let ttl = ttl_seconds.unwrap_or(default_ttl_seconds);
    let expires_at = compute_expiry(now, ttl)?;
    record.fencing = record
        .fencing
        .checked_add(1)
        .ok_or_else(|| CoreError::internal("lease fencing counter overflow"))?;
    let token = format!("note-lease-{}-{}", record.fencing, Ulid::generate());
    record.active = true;
    record.token = Some(token.clone());
    record.holder = "ai".to_string();
    record.acquired_at = Some(now);
    record.expires_at = Some(expires_at);
    record.ttl_seconds = ttl;
    save_record(vault_root, &record)?;
    if revoked {
        let marker = revocation_marker_path(vault_root, id)?;
        match fs::remove_file(&marker) {
            Ok(()) => {}
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => {
                return Err(io_context("failed to clear lease revocation marker", err));
            }
        }
    }
    Ok(LeaseGrant {
        id: id.to_string(),
        token,
        holder: record.holder,
        fencing: record.fencing,
        acquired_at: now,
        expires_at,
        ttl_seconds: ttl,
    })
}

pub fn renew_locked(
    vault_root: &Path,
    id: &str,
    token: &str,
    ttl_seconds: Option<u64>,
    default_ttl_seconds: u64,
    now: DateTime<Utc>,
) -> Result<LeaseGrant> {
    let mut record = load_record(vault_root, id)?;
    if is_revoked(vault_root, id)
        || !is_effective(&record, now)
        || record.token.as_deref() != Some(token)
    {
        return Err(CoreError::lease_lost(
            "lease token is expired, released, or has been taken over; re-read and acquire again if needed",
        ));
    }
    let ttl = ttl_seconds.unwrap_or(if record.ttl_seconds > 0 {
        record.ttl_seconds
    } else {
        default_ttl_seconds
    });
    let expires_at = compute_expiry(now, ttl)?;
    record.expires_at = Some(expires_at);
    record.ttl_seconds = ttl;
    save_record(vault_root, &record)?;
    Ok(LeaseGrant {
        id: id.to_string(),
        token: record.token.unwrap_or_default(),
        holder: record.holder,
        fencing: record.fencing,
        acquired_at: record.acquired_at.unwrap_or(now),
        expires_at,
        ttl_seconds: ttl,
    })
}

pub fn release_locked(
    vault_root: &Path,
    id: &str,
    token: &str,
    now: DateTime<Utc>,
) -> Result<LeaseRelease> {
    let mut record = load_record(vault_root, id)?;
    if is_revoked(vault_root, id)
        || !is_effective(&record, now)
        || record.token.as_deref() != Some(token)
    {
        return Err(CoreError::lease_lost(
            "lease token is expired, released, or has been taken over",
        ));
    }
    record.active = false;
    record.token = None;
    save_record(vault_root, &record)?;
    Ok(LeaseRelease {
        id: id.to_string(),
        released: true,
        fencing: record.fencing,
    })
}

/// Human takeover (or any human save) invalidates the active lease lazily.
/// The fencing counter is retained so old tokens and expired generations can
/// never match a future lease.
pub fn invalidate_locked(vault_root: &Path, id: &str) -> Result<bool> {
    let path = match lease_path(vault_root, id) {
        Ok(path) => path,
        Err(_) => return Ok(false),
    };
    if !path.exists() {
        return Ok(false);
    }
    let mut record = load_record(vault_root, id)?;
    if !record.active && record.token.is_none() {
        return Ok(false);
    }
    record.active = false;
    record.token = None;
    save_record(vault_root, &record)?;
    Ok(true)
}

/// Invalidate an active lease, falling back to a separate revocation marker
/// when the lease record itself cannot be replaced. Writers check the marker
/// first, so old tokens fail closed even while the record is busy.
pub fn invalidate_lease_locked(vault_root: &Path, id: &str) -> Result<InvalidationReport> {
    validate_lease_id(id)?;
    match invalidate_locked(vault_root, id) {
        Ok(invalidated) => Ok(InvalidationReport {
            invalidated: invalidated || is_revoked(vault_root, id),
            marker_used: false,
        }),
        Err(original_error) => {
            let marker = revocation_marker_path(vault_root, id)?;
            if let Some(parent) = marker.parent() {
                fs::create_dir_all(parent)
                    .map_err(|err| io_context("failed to create leases dir", err))?;
            }
            platform::atomic_replace(&marker, b"revoked\n").map_err(|_| original_error)?;
            Ok(InvalidationReport {
                invalidated: true,
                marker_used: true,
            })
        }
    }
}

/// Validate an MCP write against an active lease. Human writes never call this.
pub fn check_writer_locked(
    vault_root: &Path,
    id: &str,
    context: &WriteContext,
    now: DateTime<Utc>,
) -> Result<()> {
    if !context.enforce_lease {
        return Ok(());
    }
    if is_revoked(vault_root, id) {
        if context.lease_token.is_some() {
            return Err(CoreError::lease_lost(
                "lease was revoked by a human write/takeover; the token is no longer valid",
            ));
        }
        return Ok(());
    }
    let record = load_record(vault_root, id)?;
    if !record.active {
        // A token presented after release/expiry/takeover is a lost lease,
        // even if no active lease exists now.
        if context.lease_token.is_some() {
            return Err(CoreError::lease_lost(
                "lease token is expired, released, or has been taken over",
            ));
        }
        return Ok(());
    }
    let effective = is_effective(&record, now);
    match (&context.lease_token, effective) {
        (None, true) => Err(CoreError::lease_held(crate::clock::format_utc(
            record.expires_at.unwrap_or(now),
        ))),
        (None, false) => Ok(()),
        (Some(token), true) if record.token.as_deref() == Some(token.as_str()) => Ok(()),
        (Some(_), _) => Err(CoreError::lease_lost(
            "lease token does not match the active lease (expired, released, or taken over by a human)",
        )),
    }
}
