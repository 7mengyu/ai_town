//! 世界的成员与邀请码：每个小镇目录里一份 members.json（房主与成员）和 invite.json（长期邀请码），
//! 都经 storage::write_json 原子写入。房主或管理员能看邀请码和成员、重置邀请码、移出普通成员；管理员指派房主，
//! 房主自动成为成员。玩家凭邀请码加入世界，重复加入算成功；会话在内存里，成员关系落盘、重启仍在。
use crate::auth::{Auth, User};
use crate::error::ApiError;
use crate::http::{Request, Response};
use crate::App;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

/// 一个世界同时允许 2-6 名玩家；房主也是成员，占一个名额。
const MAX_MEMBERS: usize = 6;

#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct MemberEntry {
    user: String,
    joined_at: u64,
}

/// 小镇的成员关系：房主编号（未指派时为空，只有管理员能管）与成员清单。还没有文件时视为都空。
#[derive(Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct MemberFile {
    owner: Option<String>,
    members: Vec<MemberEntry>,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct InviteFile {
    code: String,
    created_at: u64,
}

pub struct Members {
    /// 数据目录：towns/ 在它下面
    root: PathBuf,
    /// 各小镇 members.json 与 invite.json 的读改写互斥
    file: Mutex<()>,
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// 读文件：还没有时给空内容（这个小镇还没人管过）
fn read_file(path: &Path) -> Result<Vec<u8>, ApiError> {
    match fs::read(path) {
        Ok(bytes) => Ok(bytes),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e.into()),
    }
}

/// 房主或管理员才管得了这个世界
fn require_manager(file: &MemberFile, actor: &User) -> Result<(), ApiError> {
    let allowed = actor.admin || file.owner.as_deref() == Some(actor.id.as_str());
    allowed
        .then_some(())
        .ok_or_else(|| ApiError::new(403, "需要房主或管理员权限"))
}

/// 把 actor 记为 file 的房主；不是成员时加进成员，满员时拒绝。
fn set_owner_in(file: &mut MemberFile, user: &User) -> Result<(), ApiError> {
    let is_member = file.members.iter().any(|m| m.user == user.id);
    if !is_member && file.members.len() >= MAX_MEMBERS {
        return Err(ApiError::bad(format!(
            "该世界玩家已满（上限 {MAX_MEMBERS} 人）"
        )));
    }
    file.owner = Some(user.id.clone());
    if !is_member {
        file.members.push(MemberEntry {
            user: user.id.clone(),
            joined_at: unix_now(),
        });
    }
    Ok(())
}

impl Members {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            file: Mutex::new(()),
        }
    }

    /// 小镇目录：有 map.json 才算小镇，否则 404。编号先过 safe_id。
    fn town_dir(&self, id: &str) -> Result<PathBuf, ApiError> {
        let dir = self.root.join("towns").join(crate::storage::safe_id(id)?);
        if !dir.join("map.json").is_file() {
            return Err(ApiError::new(404, "请求的小镇或文件不存在"));
        }
        Ok(dir)
    }

    /// 数据目录里所有编号合规的小镇，按编号排好；还没有 towns/ 时为空。
    fn town_ids(&self) -> Result<Vec<String>, ApiError> {
        let towns = self.root.join("towns");
        let entries = match fs::read_dir(&towns) {
            Ok(entries) => entries,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e.into()),
        };
        let mut ids: Vec<String> = entries
            .filter_map(|entry| entry.ok())
            .filter(|entry| entry.file_type().is_ok_and(|t| t.is_dir()))
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| crate::storage::safe_id(name).is_ok())
            .collect();
        ids.sort();
        Ok(ids)
    }

    fn lock_file(&self) -> MutexGuard<'_, ()> {
        self.file.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn read_members(&self, dir: &Path) -> Result<MemberFile, ApiError> {
        let bytes = read_file(&dir.join("members.json"))?;
        if bytes.is_empty() {
            return Ok(MemberFile::default());
        }
        serde_json::from_slice(&bytes).map_err(|e| ApiError::bad(format!("成员数据无法解析：{e}")))
    }

    fn write_members(&self, dir: &Path, file: &MemberFile) -> Result<(), ApiError> {
        let value = serde_json::to_value(file).map_err(|e| ApiError::bad(e.to_string()))?;
        crate::storage::write_json(&dir.join("members.json"), &value)
    }

    fn read_invite(&self, dir: &Path) -> Result<Option<InviteFile>, ApiError> {
        let bytes = read_file(&dir.join("invite.json"))?;
        if bytes.is_empty() {
            return Ok(None);
        }
        serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|e| ApiError::bad(format!("邀请码数据无法解析：{e}")))
    }

    fn write_invite(&self, dir: &Path, invite: &InviteFile) -> Result<(), ApiError> {
        let value = serde_json::to_value(invite).map_err(|e| ApiError::bad(e.to_string()))?;
        crate::storage::write_json(&dir.join("invite.json"), &value)
    }

    /// 拿锁、查世界、读成员、验权限。锁放在返回值里：调用方改完成员数据前不放手。
    fn managed(
        &self,
        id: &str,
        actor: &User,
    ) -> Result<(MutexGuard<'_, ()>, PathBuf, MemberFile), ApiError> {
        let dir = self.town_dir(id)?;
        let guard = self.lock_file();
        let file = self.read_members(&dir)?;
        require_manager(&file, actor)?;
        Ok((guard, dir, file))
    }

    /// 世界的邀请码；还没有就生成一个长期码。房主或管理员。
    pub fn invite_code(&self, id: &str, actor: &User) -> Result<Value, ApiError> {
        let (_guard, dir, _file) = self.managed(id, actor)?;
        let code = match self.read_invite(&dir)? {
            Some(invite) => invite.code,
            None => {
                let invite = InviteFile {
                    code: crate::token(),
                    created_at: unix_now(),
                };
                self.write_invite(&dir, &invite)?;
                invite.code
            }
        };
        Ok(json!({ "code": code }))
    }

    /// 重置邀请码：旧码作废，换一个新码。房主或管理员。
    pub fn reset_invite(&self, id: &str, actor: &User) -> Result<Value, ApiError> {
        let (_guard, dir, _file) = self.managed(id, actor)?;
        let invite = InviteFile {
            code: crate::token(),
            created_at: unix_now(),
        };
        self.write_invite(&dir, &invite)?;
        Ok(json!({ "code": invite.code }))
    }

    /// 房主与管理员看的成员名单：房主编号与各成员的编号和加入时间
    pub fn listed(&self, id: &str, actor: &User) -> Result<Value, ApiError> {
        let (_guard, _dir, file) = self.managed(id, actor)?;
        let members: Vec<Value> = file
            .members
            .iter()
            .map(|m| json!({ "user": m.user, "joined_at": m.joined_at }))
            .collect();
        Ok(json!({ "owner": file.owner, "members": members }))
    }

    /// 仅移除本镇的成员关系，仍可凭邀请码加入。
    pub fn remove(&self, id: &str, actor: &User, user: &str, auth: &Auth) -> Result<(), ApiError> {
        let (_guard, dir, mut file) = self.managed(id, actor)?;
        if file.owner.as_deref() == Some(user) {
            return Err(ApiError::new(409, "请先转交房主"));
        }
        if auth.find(user)?.is_some_and(|target| target.admin) {
            return Err(ApiError::new(403, "管理员拥有全服访问权限"));
        }
        let before = file.members.len();
        file.members.retain(|member| member.user != user);
        if file.members.len() == before {
            return Err(ApiError::new(404, "该用户不是小镇成员"));
        }
        self.write_members(&dir, &file)
    }

    /// 凭邀请码加入世界；已在成员里时直接算成功。返回 {world_id}。
    pub fn join(&self, code: &str, user: &User) -> Result<Value, ApiError> {
        let _guard = self.lock_file();
        let Some(id) = self.world_of(code)? else {
            return Err(ApiError::bad("邀请码无效"));
        };
        let dir = self.root.join("towns").join(&id);
        let mut file = self.read_members(&dir)?;
        if file.members.iter().any(|m| m.user == user.id) {
            return Ok(json!({ "world_id": id }));
        }
        if file.members.len() >= MAX_MEMBERS {
            return Err(ApiError::bad(format!(
                "该世界玩家已满（上限 {MAX_MEMBERS} 人）"
            )));
        }
        file.members.push(MemberEntry {
            user: user.id.clone(),
            joined_at: unix_now(),
        });
        self.write_members(&dir, &file)?;
        Ok(json!({ "world_id": id }))
    }

    /// 邀请码对应的小镇编号；没有小镇用这个码时为 None
    fn world_of(&self, code: &str) -> Result<Option<String>, ApiError> {
        if code.is_empty() {
            return Ok(None);
        }
        let towns = self.root.join("towns");
        for id in self.town_ids()? {
            let dir = towns.join(&id);
            if dir.join("map.json").is_file()
                && self.read_invite(&dir)?.is_some_and(|i| i.code == code)
            {
                return Ok(Some(id));
            }
        }
        Ok(None)
    }

    /// 玩家已加入的世界编号。列表按它过滤：普通玩家只看到自己加入的世界。
    pub fn joined(&self, user: &str) -> Result<HashSet<String>, ApiError> {
        let _guard = self.lock_file();
        let towns = self.root.join("towns");
        let mut joined = HashSet::new();
        for id in self.town_ids()? {
            let dir = towns.join(&id);
            if dir.join("map.json").is_file()
                && self
                    .read_members(&dir)?
                    .members
                    .iter()
                    .any(|m| m.user == user)
            {
                joined.insert(id);
            }
        }
        Ok(joined)
    }

    /// 各世界的房主（编号 -> 房主；没指派过时为 None）。列表一次读完，不在路由里重复解析成员文件。
    /// 单个世界的成员文件坏了按没有房主处理并记日志，不能拖垮整个世界列表（与删除用户的清理口径一致）。
    pub fn owners(&self) -> Result<HashMap<String, Option<String>>, ApiError> {
        let _guard = self.lock_file();
        let towns = self.root.join("towns");
        let mut owners = HashMap::new();
        for id in self.town_ids()? {
            let dir = towns.join(&id);
            if !dir.join("map.json").is_file() {
                continue;
            }
            let owner = match self.read_members(&dir) {
                Ok(file) => file.owner,
                Err(e) => {
                    eprintln!("[town-manager] 读取世界 {id} 的房主失败：{}", e.message);
                    None
                }
            };
            owners.insert(id, owner);
        }
        Ok(owners)
    }

    /// 世界管理权：管理员或该世界的房主。世界不存在时 404。
    pub fn can_manage(&self, id: &str, actor: &User) -> Result<bool, ApiError> {
        let dir = self.town_dir(id)?;
        if actor.admin {
            return Ok(true);
        }
        let _guard = self.lock_file();
        Ok(self.read_members(&dir)?.owner.as_deref() == Some(actor.id.as_str()))
    }

    /// 管理员，或者这个世界的成员，才进得去。世界不存在时 404。
    pub fn can_view(&self, id: &str, actor: &User) -> Result<bool, ApiError> {
        if actor.admin {
            return Ok(true);
        }
        let dir = self.town_dir(id)?;
        let _guard = self.lock_file();
        Ok(self
            .read_members(&dir)?
            .members
            .iter()
            .any(|m| m.user == actor.id))
    }

    /// 删除用户后清掉他在所有世界里的成员关系和房主身份；世界本身不删。没变化的文件不重写。
    /// 单个世界的成员文件读写成败不中断其他世界：成功的保留，最后把失败的世界一起报出来。
    pub fn forget_user(&self, user: &str) -> Result<(), ApiError> {
        let _guard = self.lock_file();
        let towns = self.root.join("towns");
        let mut failed = Vec::new();
        for id in self.town_ids()? {
            let dir = towns.join(&id);
            if !dir.join("map.json").is_file() {
                continue;
            }
            let cleaned = self.forget_in(&dir, user);
            if let Err(e) = cleaned {
                eprintln!("[town-manager] 清理世界 {id} 的成员失败：{}", e.message);
                failed.push(format!("{id}: {}", e.message));
            }
        }
        if failed.is_empty() {
            Ok(())
        } else {
            Err(ApiError::new(
                500,
                format!("部分世界的成员清理失败：{}", failed.join("；")),
            ))
        }
    }

    /// 清掉一个世界里某个用户的成员关系与房主身份
    fn forget_in(&self, dir: &Path, user: &str) -> Result<(), ApiError> {
        let mut file = self.read_members(dir)?;
        let members = file.members.len();
        file.members.retain(|m| m.user != user);
        let owned = file.owner.as_deref() == Some(user);
        if owned {
            file.owner = None;
        }
        if members != file.members.len() || owned {
            self.write_members(dir, &file)?;
        }
        Ok(())
    }

    /// 指派房主：房主自动成为成员；满员时不能再把非成员拉进来。
    pub fn set_owner(&self, id: &str, user: &User) -> Result<(), ApiError> {
        let dir = self.town_dir(id)?;
        let _guard = self.lock_file();
        let mut file = self.read_members(&dir)?;
        set_owner_in(&mut file, user)?;
        self.write_members(&dir, &file)
    }

    /// 保存世界后补上默认房主：还没有房主时把 actor 设为房主并加进成员；已有房主时不动。
    pub fn ensure_owner(&self, id: &str, actor: &User) -> Result<(), ApiError> {
        let dir = self.town_dir(id)?;
        let _guard = self.lock_file();
        let mut file = self.read_members(&dir)?;
        if file.owner.is_some() {
            return Ok(());
        }
        set_owner_in(&mut file, actor)?;
        self.write_members(&dir, &file)
    }

    /// 撤销房主：清空房主，成员关系保留；世界仍由管理员介入管理。
    pub fn clear_owner(&self, id: &str) -> Result<(), ApiError> {
        let dir = self.town_dir(id)?;
        let _guard = self.lock_file();
        let mut file = self.read_members(&dir)?;
        if file.owner.take().is_some() {
            self.write_members(&dir, &file)?;
        }
        Ok(())
    }
}

/// /api/worlds 的路由：凭邀请码加入世界
pub fn worlds_api(app: &App, req: &Request, rest: &str) -> Result<Response, ApiError> {
    match (req.method.as_str(), rest) {
        ("POST", "/join") => {
            let actor = app.auth.current(req)?;
            let body = crate::routes::body(req)?;
            let code = body["code"].as_str().unwrap_or_default();
            Ok(Response::json(200, &app.members.join(code, &actor)?))
        }
        _ => Err(ApiError::new(404, "操作不存在")),
    }
}

/// /api/admin/towns/<id>/owner：给世界指派房主（管理员校验在 admin_api）。
/// 目标用户必须存在且未禁用。
pub fn assign_owner(app: &App, id: &str, user_id: &str) -> Result<(), ApiError> {
    let user = app
        .auth
        .find(user_id)?
        .ok_or_else(|| ApiError::new(404, "用户不存在"))?;
    if user.disabled {
        return Err(ApiError::bad("用户已被禁用"));
    }
    app.members.set_owner(id, &user)
}
