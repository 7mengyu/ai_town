//! 玩家与新建角色的绑定：每个小镇目录里一份 characters.json，按玩家记一条。
//! 世界进程不保存绑定，管理服务这份文件是权威；删号时释放，角色留在世界里由 AI 继续生活。
use crate::auth::User;
use crate::error::ApiError;
use crate::App;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct CharacterEntry {
    pub user: String,
    pub resident_id: String,
    pub template_id: String,
    pub name: String,
    pub created_at: u64,
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct CharacterFile {
    characters: Vec<CharacterEntry>,
}

pub(crate) struct Characters {
    /// 数据目录：towns/ 在它下面
    root: PathBuf,
    /// 各小镇 characters.json 的读改写互斥
    file: Mutex<()>,
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// 读文件：还没有时给空内容（这个小镇还没人新建过角色）。
fn read_file(path: &Path) -> Result<Vec<u8>, ApiError> {
    match fs::read(path) {
        Ok(bytes) => Ok(bytes),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e.into()),
    }
}

impl Characters {
    pub(crate) fn new(root: PathBuf) -> Self {
        Self {
            root,
            file: Mutex::new(()),
        }
    }

    fn lock(&self) -> MutexGuard<'_, ()> {
        self.file.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// 小镇目录：有 map.json 才算小镇，否则 404。编号先过 safe_id。
    fn town_dir(&self, id: &str) -> Result<PathBuf, ApiError> {
        let dir = self.root.join("towns").join(crate::storage::safe_id(id)?);
        if !dir.join("map.json").is_file() {
            return Err(ApiError::new(404, "请求的小镇或文件不存在"));
        }
        Ok(dir)
    }

    fn read(&self, dir: &Path) -> Result<CharacterFile, ApiError> {
        let bytes = read_file(&dir.join("characters.json"))?;
        if bytes.is_empty() {
            return Ok(CharacterFile::default());
        }
        serde_json::from_slice(&bytes)
            .map_err(|e| ApiError::bad(format!("角色绑定数据无法解析：{e}")))
    }

    fn write(&self, dir: &Path, file: &CharacterFile) -> Result<(), ApiError> {
        let value = serde_json::to_value(file).map_err(|e| ApiError::bad(e.to_string()))?;
        crate::storage::write_json(&dir.join("characters.json"), &value)
    }

    /// 这位玩家在这个世界里的新建角色。
    pub(crate) fn mine(&self, id: &str, user: &str) -> Result<Option<CharacterEntry>, ApiError> {
        let dir = self.town_dir(id)?;
        let _guard = self.lock();
        Ok(self
            .read(&dir)?
            .characters
            .into_iter()
            .find(|entry| entry.user == user))
    }

    /// 记下绑定：同一玩家已有条目时替换，别人的保留。
    pub(crate) fn bind(&self, id: &str, entry: CharacterEntry) -> Result<(), ApiError> {
        let dir = self.town_dir(id)?;
        let _guard = self.lock();
        let mut file = self.read(&dir)?;
        file.characters.retain(|current| current.user != entry.user);
        file.characters.push(entry);
        self.write(&dir, &file)
    }

    /// 先隔离旧绑定再重置，避免写盘失败后旧居民编号被新人口复用。
    /// 回调错误的布尔值表示已确认世界未改变；超时等结果不明时保留隔离备份，不恢复旧绑定。
    pub(crate) fn reset(
        &self,
        id: &str,
        command: impl FnOnce() -> Result<(), (ApiError, bool)>,
    ) -> Result<(), ApiError> {
        let dir = self.town_dir(id)?;
        let _guard = self.lock();
        let path = dir.join("characters.json");
        let backup = dir.join(format!("characters.before-reset-{}.json", crate::token()));
        let backed_up = match fs::rename(&path, &backup) {
            Ok(()) => true,
            Err(error) if error.kind() == io::ErrorKind::NotFound => false,
            Err(error) => return Err(error.into()),
        };
        let restore = || -> Result<(), ApiError> {
            if backed_up {
                fs::rename(&backup, &path)?;
            }
            Ok(())
        };
        if let Err(error) = self.write(&dir, &CharacterFile::default()) {
            return match restore() {
                Ok(()) => Err(error),
                Err(rollback) => Err(ApiError::new(
                    500,
                    format!(
                        "世界尚未重置；角色绑定恢复失败：{}；备份保留在 {}。原错误：{}",
                        rollback.message,
                        backup.display(),
                        error.message
                    ),
                )),
            };
        }
        match command() {
            Ok(()) => {
                if backed_up {
                    if let Err(error) = fs::remove_file(&backup) {
                        eprintln!("[town-manager] 世界 {id} 已重置，隔离的旧角色绑定备份未能清理：{error}");
                    }
                }
                Ok(())
            }
            Err((error, true)) => match restore() {
                Ok(()) => Err(error),
                Err(rollback) => Err(ApiError::new(
                    500,
                    format!(
                        "{}；角色绑定恢复失败：{}；备份保留在 {}",
                        error.message,
                        rollback.message,
                        backup.display()
                    ),
                )),
            },
            Err((error, false)) => Err(ApiError::new(
                error.status,
                format!(
                    "{}；重置结果尚未确认，旧角色绑定已隔离{}，请核对世界状态后再操作",
                    error.message,
                    if backed_up {
                        format!("到 {}", backup.display())
                    } else {
                        String::new()
                    }
                ),
            )),
        }
    }

    /// 只在绑定仍指向核对过的居民时释放；没有匹配条目时不重写文件并返回 false。
    pub(crate) fn release_if(
        &self,
        id: &str,
        user: &str,
        resident_id: &str,
    ) -> Result<bool, ApiError> {
        let dir = self.town_dir(id)?;
        let _guard = self.lock();
        let mut file = self.read(&dir)?;
        let before = file.characters.len();
        file.characters
            .retain(|entry| !(entry.user == user && entry.resident_id == resident_id));
        if file.characters.len() == before {
            return Ok(false);
        }
        self.write(&dir, &file)?;
        Ok(true)
    }

    /// 删除用户后清掉他在所有世界里的角色绑定；世界与居民本身不删，角色留给 AI。
    /// 单个世界的文件读写失败不中断其他世界，最后把失败的一起报出来。
    pub(crate) fn forget_user(&self, user: &str) -> Result<(), ApiError> {
        let _guard = self.lock();
        let towns = self.root.join("towns");
        let mut failed = Vec::new();
        for id in town_ids(&towns)? {
            let dir = towns.join(&id);
            if !dir.join("map.json").is_file() {
                continue;
            }
            if let Err(e) = self.release_in(&dir, user) {
                eprintln!("[town-manager] 清理世界 {id} 的角色绑定失败：{}", e.message);
                failed.push(format!("{id}: {}", e.message));
            }
        }
        if failed.is_empty() {
            Ok(())
        } else {
            Err(ApiError::new(
                500,
                format!("部分世界的角色绑定清理失败：{}", failed.join("；")),
            ))
        }
    }

    fn release_in(&self, dir: &Path, user: &str) -> Result<(), ApiError> {
        let mut file = self.read(dir)?;
        let before = file.characters.len();
        file.characters.retain(|entry| entry.user != user);
        if file.characters.len() != before {
            self.write(dir, &file)?;
        }
        Ok(())
    }
}

/// 数据目录里所有编号合规的小镇，按编号排好；还没有 towns/ 时为空。
fn town_ids(towns: &Path) -> Result<Vec<String>, ApiError> {
    let entries = match fs::read_dir(towns) {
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

/// 向世界询问居民是否还在、是否活着。连接或超时是接口错误，不能当成死亡释放绑定。
fn resident_status(endpoint: &str, resident_id: &str) -> Result<(bool, bool), ApiError> {
    let request_id = crate::token();
    let reply = crate::ws::query(
        endpoint,
        Some(&json!({
            "type": "get_resident_status",
            "request_id": request_id,
            "resident_id": resident_id,
        })),
        |message| {
            message["type"] == "resident_status" && message["request_id"] == request_id.as_str()
        },
    )
    .map_err(|e| ApiError::new(502, e.message))?;
    Ok((reply["exists"] == true, reply["alive"] == true))
}

/// GET /api/towns/<id>/characters：这位玩家的绑定与还能选的角色。
pub(crate) fn list(app: &App, id: &str, user: &User) -> Result<Value, ApiError> {
    if !app.members.can_view(id, user)? {
        return Err(ApiError::new(403, "需要先加入这个世界"));
    }
    if !app.hosts.is_running(id) {
        return Err(ApiError::new(409, "请先进入小镇"));
    }
    let endpoint = app
        .hosts
        .endpoint(id)
        .ok_or_else(|| ApiError::new(409, "请先进入小镇"))?;
    let population = crate::ws::query(
        &endpoint,
        Some(&json!({ "type": "get_population" })),
        |message| message["type"] == "population",
    )?;
    let view = &population["population"];
    let joined: HashSet<&str> = view["residents"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|resident| resident["template_id"].as_str())
        .collect();
    let templates: Vec<Value> = app
        .library
        .list()?
        .into_iter()
        .filter(|template| !template.archived && !joined.contains(template.template_id.as_str()))
        .map(|template| {
            json!({
                "template_id": template.template_id,
                "version": template.version,
                "name": template.fields.name,
                "intro": template.fields.intro,
                "tags": template.fields.tags,
                "appearance": template.fields.appearance,
            })
        })
        .collect();
    let binding = match app.characters.mine(id, &user.id)? {
        Some(entry) => {
            let (exists, alive) = resident_status(&endpoint, &entry.resident_id)?;
            if exists && alive {
                Some(entry)
            } else {
                app.characters
                    .release_if(id, &user.id, &entry.resident_id)?;
                None
            }
        }
        None => None,
    };
    Ok(json!({ "binding": binding, "templates": templates }))
}

/// POST /api/towns/<id>/characters：从角色库新建角色并绑定到玩家。
pub(crate) fn create(app: &App, id: &str, user: &User, body: &Value) -> Result<Value, ApiError> {
    if !app.members.can_view(id, user)? {
        return Err(ApiError::new(403, "需要先加入这个世界"));
    }
    if !app.hosts.is_running(id) {
        return Err(ApiError::new(409, "请先进入小镇"));
    }
    let endpoint = app
        .hosts
        .endpoint(id)
        .ok_or_else(|| ApiError::new(409, "请先进入小镇"))?;
    let template_id = body["template_id"]
        .as_str()
        .filter(|id| !id.trim().is_empty())
        .ok_or_else(|| ApiError::bad("请选择角色"))?;
    let template_version = body["template_version"]
        .as_u64()
        .ok_or_else(|| ApiError::bad("缺少模板版本"))?;
    let name = body["name"]
        .as_str()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_owned);

    if let Some(entry) = app.characters.mine(id, &user.id)? {
        let (exists, alive) = resident_status(&endpoint, &entry.resident_id)?;
        if exists && alive {
            return Err(ApiError::new(
                409,
                "你已经有角色了；等到角色死亡或先附身其他居民再新建",
            ));
        }
        // 角色已死或不在世界里：释放旧绑定，允许重新从角色库选择。
        app.characters
            .release_if(id, &user.id, &entry.resident_id)?;
    }
    let (template, _) = app.library.get(template_id)?;
    if template.archived {
        return Err(ApiError::new(409, "这个角色已经收起，换一个吧"));
    }
    if template.version != template_version {
        return Err(ApiError::new(
            409,
            format!("角色已更新到第 {} 版，请刷新后重试", template.version),
        ));
    }

    let population = crate::ws::query(
        &endpoint,
        Some(&json!({ "type": "get_population" })),
        |message| message["type"] == "population",
    )?;
    let world_id = population["population"]["world_id"]
        .as_str()
        .ok_or_else(|| ApiError::new(409, "世界没有准备好，请稍后重试"))?;
    let joined: HashSet<&str> = population["population"]["residents"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|resident| resident["template_id"].as_str())
        .collect();
    if joined.contains(template_id) {
        return Err(ApiError::new(409, "这个角色已经在世界里了，换一个吧"));
    }
    let request_id = crate::token();
    let command = json!({
        "type": "create_player_character",
        "request_id": request_id,
        "world_id": world_id,
        "player_id": user.id,
        "template_id": template_id,
        "template_version": template_version,
        "name": name,
        "template": template,
    });
    let reply = crate::ws::query(&endpoint, Some(&command), |message| {
        message["type"] == "character_created" && message["request_id"] == request_id.as_str()
    })?;
    if reply["ok"] != true {
        return Err(ApiError::new(
            409,
            reply["message"]
                .as_str()
                .filter(|message| !message.is_empty())
                .unwrap_or("世界没有接受这个角色"),
        ));
    }
    let resident_id = reply["resident_id"]
        .as_str()
        .ok_or_else(|| ApiError::new(409, "世界没有返回角色编号，请稍后重试"))?
        .to_owned();
    let name = reply["name"]
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| template.fields.name.clone());
    let entry = CharacterEntry {
        user: user.id.clone(),
        resident_id,
        template_id: template.template_id.clone(),
        name,
        created_at: unix_now(),
    };
    app.characters.bind(id, entry.clone())?;
    Ok(json!({ "binding": entry }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "town-manager-characters-{name}-{}-{}",
            std::process::id(),
            unix_now_nanos()
        ));
        fs::create_dir_all(dir.join("towns/demo")).unwrap();
        fs::write(dir.join("towns/demo/map.json"), "{}").unwrap();
        dir
    }

    fn unix_now_nanos() -> u128 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    }

    fn entry(user: &str, resident_id: &str) -> CharacterEntry {
        CharacterEntry {
            user: user.into(),
            resident_id: resident_id.into(),
            template_id: "tpl_alpha".into(),
            name: "Alpha".into(),
            created_at: 1,
        }
    }

    /// 释放必须和核对过的居民编号一致：并发新建后，旧请求不能删掉新绑定。
    #[test]
    fn release_if_only_removes_the_binding_that_was_checked() {
        let dir = scratch_dir("release-if");
        let characters = Characters::new(dir.clone());
        characters
            .bind("demo", entry("player", "resident-a"))
            .unwrap();

        assert!(!characters
            .release_if("demo", "player", "resident-other")
            .unwrap());
        assert_eq!(
            characters
                .mine("demo", "player")
                .unwrap()
                .unwrap()
                .resident_id,
            "resident-a"
        );

        assert!(characters
            .release_if("demo", "player", "resident-a")
            .unwrap());
        assert!(characters.mine("demo", "player").unwrap().is_none());

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn unconfirmed_reset_keeps_old_bindings_quarantined() {
        let dir = scratch_dir("reset-unconfirmed");
        let characters = Characters::new(dir.clone());
        characters
            .bind("demo", entry("player", "resident_001"))
            .unwrap();
        let error = characters
            .reset("demo", || Err((ApiError::bad("世界连接已断开"), false)))
            .unwrap_err();
        assert!(error.message.contains("重置结果尚未确认"));
        assert!(characters.mine("demo", "player").unwrap().is_none());
        let backup = fs::read_dir(dir.join("towns/demo"))
            .unwrap()
            .flatten()
            .find(|file| {
                file.file_name()
                    .to_string_lossy()
                    .starts_with("characters.before-reset-")
            })
            .expect("结果不明时保留原绑定备份");
        let original: CharacterFile =
            serde_json::from_slice(&fs::read(backup.path()).unwrap()).unwrap();
        assert_eq!(original.characters[0].resident_id, "resident_001");
        characters
            .bind("demo", entry("another-player", "resident_001"))
            .unwrap();
        assert!(characters.mine("demo", "player").unwrap().is_none());
        let _ = fs::remove_dir_all(dir);
    }
}
