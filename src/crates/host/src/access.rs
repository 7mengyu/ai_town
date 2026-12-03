//! 只读管理服务原子替换的用户与本镇成员文件。授权域是镇编号，重置存档不会改变成员关系。
use host::player_token::PlayerIdentity;
use protocol::WorldRole as Role;
use serde::Deserialize;
use std::{
    fs,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Clone)]
pub(crate) struct TownAccess {
    pub root: PathBuf,
    pub town: String,
}

#[derive(Deserialize)]
struct Users {
    users: Vec<User>,
}
#[derive(Deserialize)]
struct User {
    id: String,
    admin: bool,
    #[serde(default)]
    disabled: bool,
}
#[derive(Deserialize)]
struct Members {
    owner: Option<String>,
    members: Vec<Member>,
}
#[derive(Deserialize)]
struct Member {
    user: String,
}

impl TownAccess {
    pub fn role(&self, player: &PlayerIdentity) -> Option<Role> {
        if SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs() > player.expires {
            return None;
        }
        let users: Users =
            serde_json::from_slice(&fs::read(self.root.join("users.json")).ok()?).ok()?;
        let user = users
            .users
            .iter()
            .find(|u| u.id == player.id && !u.disabled)?;
        if user.admin {
            return Some(Role::Admin);
        }
        let path = self
            .root
            .join("towns")
            .join(&self.town)
            .join("members.json");
        let members: Members = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
        members
            .members
            .iter()
            .any(|m| m.user == player.id)
            .then(|| {
                if members.owner.as_deref() == Some(&player.id) {
                    Role::Owner
                } else {
                    Role::Member
                }
            })
    }
}
