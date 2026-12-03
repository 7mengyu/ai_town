//! 登录失败按 IP 锁定：同一 IP 连续 5 次失败锁定 99 天，成功清零。
//! 锁定状态持久化到 <root>/login-locks.json，读取时清理已过期记录。
use crate::error::ApiError;
use serde_json::json;
use std::collections::HashMap;
use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

/// 99 天（秒）
const LOCK_SECS: u64 = 99 * 24 * 3600;
/// 连续失败多少次后锁定
const LOCK_THRESHOLD: u32 = 5;

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct LockRecord {
    failures: u32,
    locked_until: Option<u64>,
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct LockFile {
    locks: HashMap<String, LockRecord>,
}

pub struct LoginGuard {
    root: PathBuf,
    records: Mutex<HashMap<String, LockRecord>>,
}

impl LoginGuard {
    pub fn new(root: PathBuf) -> Result<Self, ApiError> {
        let guard = Self {
            root,
            records: Mutex::new(HashMap::new()),
        };
        guard.load()?;
        Ok(guard)
    }

    /// 归一化 IP：IPv4 映射的 IPv6 按 IPv4 记录
    fn normalize(ip: &str) -> String {
        match ip.parse::<IpAddr>() {
            Ok(IpAddr::V6(v6)) => {
                if let Some(v4) = v6.to_ipv4_mapped() {
                    return v4.to_string();
                }
                ip.to_string()
            }
            _ => ip.to_string(),
        }
    }

    fn load(&self) -> Result<(), ApiError> {
        let path = self.root.join("login-locks.json");
        let bytes = match std::fs::read(&path) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(ApiError::from(e)),
        };
        if bytes.is_empty() {
            return Ok(());
        }
        let file: LockFile = serde_json::from_slice(&bytes)
            .map_err(|e| ApiError::bad(format!("锁定数据无法解析：{e}")))?;
        let now = unix_now();
        let mut records = self.records.lock().unwrap();
        for (ip, record) in file.locks {
            // 清理已过期记录：锁定期已过的清零
            if record.locked_until.is_some_and(|t| t <= now) {
                continue;
            }
            records.insert(ip, record);
        }
        Ok(())
    }

    fn save(&self) -> Result<(), ApiError> {
        let records = self.records.lock().unwrap();
        let locks: HashMap<String, LockRecord> = records.clone();
        let file = LockFile { locks };
        let value = serde_json::to_value(&file).map_err(|e| ApiError::bad(e.to_string()))?;
        crate::storage::write_json(&self.root.join("login-locks.json"), &value)
    }

    /// 检查 IP 是否被锁定。返回 None 表示未锁定，Some 返回锁定剩余描述
    pub fn check(&self, ip: &str) -> Result<(), ApiError> {
        let ip = Self::normalize(ip);
        let records = self.records.lock().unwrap();
        if let Some(record) = records.get(&ip) {
            if let Some(until) = record.locked_until {
                let now = unix_now();
                if now < until {
                    return Err(ApiError::new(
                        429,
                        "登录失败次数过多，该 IP 已被锁定，请联系管理员解锁",
                    ));
                }
            }
        }
        Ok(())
    }

    /// 记录一次登录失败。返回是否触发了锁定
    pub fn record_failure(&self, ip: &str) -> Result<(), ApiError> {
        let ip = Self::normalize(ip);
        let mut records = self.records.lock().unwrap();
        let entry = records.entry(ip.clone()).or_insert(LockRecord {
            failures: 0,
            locked_until: None,
        });
        entry.failures += 1;
        if entry.failures >= LOCK_THRESHOLD {
            entry.locked_until = Some(unix_now() + LOCK_SECS);
        }
        drop(records);
        self.save()
    }

    /// 登录成功，清零该 IP 的失败记录
    pub fn record_success(&self, ip: &str) -> Result<(), ApiError> {
        let ip = Self::normalize(ip);
        let mut records = self.records.lock().unwrap();
        records.remove(&ip);
        drop(records);
        self.save()
    }

    /// 管理员查看全部锁定记录（含未达阈值的失败计数）
    pub fn locks(&self) -> Result<Vec<serde_json::Value>, ApiError> {
        let records = self.records.lock().unwrap();
        let mut items: Vec<_> = records
            .iter()
            .map(|(ip, r)| {
                json!({
                    "ip": ip,
                    "failures": r.failures,
                    "locked_until": r.locked_until.unwrap_or(0),
                })
            })
            .collect();
        items.sort_by(|a, b| a["ip"].as_str().cmp(&b["ip"].as_str()));
        Ok(items)
    }

    /// 管理员解锁指定 IP
    pub fn unlock(&self, ip: &str) -> Result<(), ApiError> {
        let ip = Self::normalize(ip);
        let mut records = self.records.lock().unwrap();
        records.remove(&ip);
        drop(records);
        self.save()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_corrupt_lock_file_blocks_startup_instead_of_clearing_locks() {
        let dir = std::env::temp_dir().join(format!(
            "town-login-lock-corrupt-{}-{}",
            std::process::id(),
            unix_now()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("login-locks.json"), "{not json").unwrap();
        assert!(LoginGuard::new(dir.clone()).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
