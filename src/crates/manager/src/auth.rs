//! 用户账户与登录：邀请码注册、口令加盐慢哈希、会话 Cookie、管理员环境变量同步与用户管理。
//! 用户存 <root>/users.json（只存哈希与盐，不存明文），注册码存 <root>/register-codes.json，
//! 两个文件都经 storage::write_json 原子写入。会话在内存里：服务重启后需重新登录。
//! 管理员由环境变量 TOWN_ADMIN_USER / TOWN_ADMIN_PASSWORD 每次启动时同步，口令不进日志与接口返回。
use crate::error::ApiError;
use crate::http::{Request, Response};
use crate::App;
use argon2::{Algorithm, Argon2, Params, Version};
use rand::RngCore;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// 用户登录会话的 Cookie：HttpOnly、SameSite=Lax、7 天有效；与 town_session（应用壳会话）互不相干
pub const USER_COOKIE: &str = "town_user";
const ADMIN_USER_ENV: &str = "TOWN_ADMIN_USER";
const ADMIN_PASSWORD_ENV: &str = "TOWN_ADMIN_PASSWORD";
const SESSION_SECS: u64 = 7 * 24 * 3600;
const SALT_BYTES: usize = 16;
const HASH_BYTES: usize = 32;

/// 口令哈希：Argon2id（19 MiB 内存、2 轮、单线程），每个用户一份随机盐，盐与哈希都存十六进制。
fn hash_password(password: &str, salt: &[u8]) -> Result<[u8; HASH_BYTES], ApiError> {
    let params = Params::new(19456, 2, 1, Some(HASH_BYTES)).expect("Argon2id 参数有效");
    let mut out = [0u8; HASH_BYTES];
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(password.as_bytes(), salt, &mut out)
        .map_err(|e| {
            eprintln!("[town-manager] 口令哈希失败：{e}");
            ApiError::new(500, "服务内部错误")
        })?;
    Ok(out)
}

/// 恒定时间比较，避免比较耗时泄露口令前缀
fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |diff, (a, b)| diff | (a ^ b)) == 0
}

fn verify_password(password: &str, user: &User) -> bool {
    match (from_hex(&user.salt), from_hex(&user.password_hash)) {
        (Some(salt), Some(expected)) => {
            hash_password(password, &salt).is_ok_and(|actual| constant_time_eq(&actual, &expected))
        }
        _ => false,
    }
}

fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn from_hex(text: &str) -> Option<Vec<u8>> {
    let value = |b: u8| (b as char).to_digit(16).map(|d| d as u8);
    let bytes = text.as_bytes();
    if bytes.len() % 2 != 0 {
        return None;
    }
    (0..bytes.len())
        .step_by(2)
        .map(|i| Some(value(bytes[i])? * 16 + value(bytes[i + 1])?))
        .collect()
}

fn random_salt() -> [u8; SALT_BYTES] {
    let mut salt = [0u8; SALT_BYTES];
    rand::thread_rng().fill_bytes(&mut salt);
    salt
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// 昵称 2-16 个字符，可用中文、字母、数字、下划线
fn validate_nickname(nickname: &str) -> Result<(), ApiError> {
    let count = nickname.chars().count();
    if (2..=16).contains(&count) && nickname.chars().all(|c| c == '_' || c.is_alphanumeric()) {
        Ok(())
    } else {
        Err(ApiError::bad(
            "昵称须为 2-16 个字符，可用中文、字母、数字或下划线",
        ))
    }
}

/// 口令 8-64 个字符
fn validate_password(password: &str) -> Result<(), ApiError> {
    if (8..=64).contains(&password.chars().count()) {
        Ok(())
    } else {
        Err(ApiError::bad("口令须为 8-64 个字符"))
    }
}

/// 可用管理员数：既是管理员又没被禁用
fn usable_admins(users: &[User]) -> usize {
    users.iter().filter(|u| u.admin && !u.disabled).count()
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct User {
    pub id: String,
    pub(crate) nickname: String,
    password_hash: String,
    salt: String,
    pub admin: bool,
    #[serde(default)]
    pub disabled: bool,
    created_at: u64,
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct UserFile {
    users: Vec<User>,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct RegisterCode {
    code: String,
    created_at: u64,
    #[serde(default)]
    used_by: Option<String>,
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct CodeFile {
    codes: Vec<RegisterCode>,
}

impl User {
    fn create(nickname: &str, password: &str, admin: bool) -> Result<Self, ApiError> {
        let mut user = Self {
            id: crate::token(),
            nickname: nickname.to_owned(),
            password_hash: String::new(),
            salt: String::new(),
            admin,
            disabled: false,
            created_at: unix_now(),
        };
        user.set_password(password)?;
        Ok(user)
    }

    fn set_password(&mut self, password: &str) -> Result<(), ApiError> {
        let salt = random_salt();
        self.password_hash = to_hex(&hash_password(password, &salt)?);
        self.salt = to_hex(&salt);
        Ok(())
    }

    /// 给本人看的：昵称与管理员标记
    fn public(&self) -> Value {
        json!({ "id": self.id, "nickname": self.nickname, "admin": self.admin })
    }

    /// 给管理员列表看的：多带禁用与创建时间，不带口令哈希与盐
    fn listed(&self) -> Value {
        json!({
            "id": self.id,
            "nickname": self.nickname,
            "admin": self.admin,
            "disabled": self.disabled,
            "created_at": self.created_at,
        })
    }
}

impl RegisterCode {
    fn listed(&self) -> Value {
        json!({ "code": self.code, "created_at": self.created_at, "used_by": self.used_by })
    }
}

struct Session {
    user: String,
    expires: Instant,
}

pub struct Auth {
    /// users.json 与 register-codes.json 所在目录（与 towns/ 同级）
    root: PathBuf,
    /// 两个文件的读改写互斥
    file: Mutex<()>,
    /// 登录会话：token -> 用户与过期时间
    sessions: Mutex<HashMap<String, Session>>,
}

impl Auth {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            file: Mutex::new(()),
            sessions: Mutex::new(HashMap::new()),
        }
    }

    /// 启动时同步环境变量指定的管理员：不存在则创建，存在则覆盖口令并置为可用管理员。
    /// 两个变量都设置才生效；口令只写进哈希，不进日志与接口返回。
    pub fn sync_admin(&self) -> Result<(), ApiError> {
        let (Ok(user), Ok(password)) = (
            std::env::var(ADMIN_USER_ENV),
            std::env::var(ADMIN_PASSWORD_ENV),
        ) else {
            return Ok(());
        };
        if user.is_empty() || password.is_empty() {
            return Ok(());
        }
        self.edit(|users, _| {
            match users.iter_mut().find(|u| u.nickname == user) {
                Some(admin) => {
                    admin.set_password(&password)?;
                    admin.admin = true;
                    admin.disabled = false;
                }
                None => users.push(User::create(&user, &password, true)?),
            }
            Ok(((), true))
        })
    }

    /// 登录成功返回用户与会话 token；昵称或口令错、账号被禁用都给同一句提示。
    /// 账号不存在也走一遍哈希，响应时间不泄露账号是否存在。
    pub fn login(&self, nickname: &str, password: &str) -> Result<(User, String), ApiError> {
        let users = self.read_users()?;
        let Some(user) = users.iter().find(|u| u.nickname == nickname) else {
            let _ = hash_password(password, &[0u8; SALT_BYTES]);
            return Err(ApiError::new(401, "昵称或口令错误"));
        };
        if user.disabled || !verify_password(password, user) {
            return Err(ApiError::new(401, "昵称或口令错误"));
        }
        let token = self.start_session(&user.id);
        Ok((user.clone(), token))
    }

    /// 登录，带 IP 锁定检查。先查锁，再验口令，最后记录成功或失败
    pub fn login_with_lock(
        app: &App,
        ip: &str,
        nickname: &str,
        password: &str,
    ) -> Result<(User, String), ApiError> {
        // 先查锁定：若已锁定直接返回 429，不执行哈希
        app.login_guard.check(ip)?;
        match app.auth.login(nickname, password) {
            Ok((user, token)) => {
                app.login_guard.record_success(ip)?;
                Ok((user, token))
            }
            Err(e) => {
                if e.status == 401 {
                    app.login_guard.record_failure(ip)?;
                    // 再查一次：刚才的失败恰好触发锁定
                    app.login_guard.check(ip)?;
                }
                Err(e)
            }
        }
    }

    /// 凭注册码注册：码一次性使用，昵称全局唯一；注册即登录
    pub fn register(
        &self,
        code: &str,
        nickname: &str,
        password: &str,
    ) -> Result<(User, String), ApiError> {
        validate_nickname(nickname)?;
        validate_password(password)?;
        let user = self.edit(|users, codes| {
            let Some(entry) = codes
                .iter_mut()
                .find(|c| c.code == code && c.used_by.is_none())
            else {
                return Err(ApiError::bad("注册码无效或已使用"));
            };
            if users.iter().any(|u| u.nickname == nickname) {
                return Err(ApiError::bad("昵称已被使用"));
            }
            let user = User::create(nickname, password, false)?;
            entry.used_by = Some(user.id.clone());
            users.push(user.clone());
            Ok((user, true))
        })?;
        let token = self.start_session(&user.id);
        Ok((user, token))
    }

    pub fn logout(&self, token: &str) {
        self.lock_sessions().remove(token);
    }

    /// 请求对应的登录用户；无 Cookie、会话过期、用户被禁用或删除都算未登录
    pub fn current(&self, req: &Request) -> Result<User, ApiError> {
        let token = req
            .cookie(USER_COOKIE)
            .ok_or_else(|| ApiError::new(401, "请先登录"))?;
        let id = self
            .session_user(token)
            .ok_or_else(|| ApiError::new(401, "请先登录"))?;
        self.read_users()?
            .into_iter()
            .find(|u| u.id == id && !u.disabled)
            .ok_or_else(|| ApiError::new(401, "请先登录"))
    }

    /// 按编号找用户（指派房主这类接口要确认目标存在）
    pub fn find(&self, id: &str) -> Result<Option<User>, ApiError> {
        Ok(self.read_users()?.into_iter().find(|u| u.id == id))
    }

    /// 用户列表（管理员用）：不含口令哈希与盐
    pub fn users(&self) -> Result<Vec<Value>, ApiError> {
        let mut users = self.read_users()?;
        users.sort_by(|a, b| {
            a.created_at
                .cmp(&b.created_at)
                .then_with(|| a.id.cmp(&b.id))
        });
        Ok(users.iter().map(User::listed).collect())
    }

    /// 管理员直接创建账号：不消耗注册码，也不为新用户签发或替换当前会话。
    fn create_user(&self, nickname: &str, password: &str, admin: bool) -> Result<Value, ApiError> {
        validate_nickname(nickname)?;
        validate_password(password)?;
        self.edit(|users, _| {
            if users.iter().any(|u| u.nickname == nickname) {
                return Err(ApiError::bad("昵称已被使用"));
            }
            let user = User::create(nickname, password, admin)?;
            let value = user.listed();
            users.push(user);
            Ok((value, true))
        })
    }

    /// 重置口令后，该用户的旧口令与旧会话一起失效
    pub fn reset_password(&self, id: &str, password: &str) -> Result<(), ApiError> {
        validate_password(password)?;
        self.edit(|users, _| {
            let Some(user) = users.iter_mut().find(|u| u.id == id) else {
                return Err(ApiError::new(404, "用户不存在"));
            };
            user.set_password(password)?;
            Ok(((), true))
        })?;
        self.drop_sessions(id);
        Ok(())
    }

    /// 禁用或启用用户。管理员不能禁用自己；要禁用的是可用管理员时，必须还剩别的可用管理员
    pub fn set_disabled(&self, id: &str, disabled: bool, actor: &User) -> Result<(), ApiError> {
        if disabled && id == actor.id {
            return Err(ApiError::new(403, "管理员不能禁用自己"));
        }
        self.edit(|users, _| {
            let usable = usable_admins(users);
            let Some(user) = users.iter_mut().find(|u| u.id == id) else {
                return Err(ApiError::new(404, "用户不存在"));
            };
            if disabled && user.admin && usable <= 1 {
                return Err(ApiError::new(403, "至少保留一个可用的管理员"));
            }
            user.disabled = disabled;
            Ok(((), true))
        })?;
        if disabled {
            self.drop_sessions(id);
        }
        Ok(())
    }

    /// 授予或撤销管理员。撤的是最后一个可用管理员时拒绝
    pub fn set_admin(&self, id: &str, admin: bool) -> Result<(), ApiError> {
        self.edit(|users, _| {
            let usable = usable_admins(users);
            let Some(user) = users.iter_mut().find(|u| u.id == id) else {
                return Err(ApiError::new(404, "用户不存在"));
            };
            if !admin && user.admin && !user.disabled && usable <= 1 {
                return Err(ApiError::new(403, "至少保留一个可用的管理员"));
            }
            user.admin = admin;
            Ok(((), true))
        })
    }

    /// 删除用户。管理员不能删除自己；删的是可用管理员时，必须还剩别的可用管理员。
    /// 账号删掉后由成员模块清掉他在各世界的成员关系与房主身份（见 members::forget_user）。
    pub fn delete(&self, id: &str, actor: &User) -> Result<(), ApiError> {
        if id == actor.id {
            return Err(ApiError::new(403, "管理员不能删除自己"));
        }
        self.edit(|users, _| {
            let index = users
                .iter()
                .position(|u| u.id == id)
                .ok_or_else(|| ApiError::new(404, "用户不存在"))?;
            if users[index].admin && !users[index].disabled && usable_admins(users) <= 1 {
                return Err(ApiError::new(403, "至少保留一个可用的管理员"));
            }
            users.remove(index);
            Ok(((), true))
        })?;
        self.drop_sessions(id);
        Ok(())
    }

    /// 生成一个一次性注册码
    pub fn create_code(&self) -> Result<Value, ApiError> {
        self.edit(|_, codes| {
            let code = RegisterCode {
                code: crate::token(),
                created_at: unix_now(),
                used_by: None,
            };
            let value = code.listed();
            codes.push(code);
            Ok((value, true))
        })
    }

    /// 删除注册码或已使用记录；不触碰使用该码注册的用户。
    pub fn delete_code(&self, code: &str) -> Result<(), ApiError> {
        self.edit(|_, codes| {
            let index = codes
                .iter()
                .position(|entry| entry.code == code)
                .ok_or_else(|| ApiError::new(404, "注册码不存在"))?;
            codes.remove(index);
            Ok(((), true))
        })
    }

    /// 注册码列表（管理员用）：用过的带着被谁用
    pub fn codes(&self) -> Result<Vec<Value>, ApiError> {
        Ok(self
            .read_codes()?
            .iter()
            .map(RegisterCode::listed)
            .collect())
    }

    /// 两个文件一起读改写，全程互斥；闭包返回（结果，是否落盘）。注册码的消耗和昵称唯一
    /// 检查都在锁内，防止并发下同一个码或同一个昵称被注册两次。
    fn edit<T>(
        &self,
        change: impl FnOnce(&mut Vec<User>, &mut Vec<RegisterCode>) -> Result<(T, bool), ApiError>,
    ) -> Result<T, ApiError> {
        let _guard = self.lock_file();
        let mut users = self.read_users()?;
        let mut codes = self.read_codes()?;
        let (value, changed) = change(&mut users, &mut codes)?;
        if changed {
            self.write_users(&users)?;
            self.write_codes(&codes)?;
        }
        Ok(value)
    }

    fn lock_file(&self) -> MutexGuard<'_, ()> {
        self.file.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn lock_sessions(&self) -> MutexGuard<'_, HashMap<String, Session>> {
        self.sessions.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn read_users(&self) -> Result<Vec<User>, ApiError> {
        let bytes = read_file(&self.root.join("users.json"))?;
        if bytes.is_empty() {
            return Ok(Vec::new());
        }
        let file: UserFile = serde_json::from_slice(&bytes)
            .map_err(|e| ApiError::bad(format!("用户数据无法解析：{e}")))?;
        Ok(file.users)
    }

    fn read_codes(&self) -> Result<Vec<RegisterCode>, ApiError> {
        let bytes = read_file(&self.root.join("register-codes.json"))?;
        if bytes.is_empty() {
            return Ok(Vec::new());
        }
        let file: CodeFile = serde_json::from_slice(&bytes)
            .map_err(|e| ApiError::bad(format!("注册码数据无法解析：{e}")))?;
        Ok(file.codes)
    }

    fn write_users(&self, users: &[User]) -> Result<(), ApiError> {
        let value = serde_json::to_value(UserFile {
            users: users.to_vec(),
        })
        .map_err(|e| ApiError::bad(e.to_string()))?;
        crate::storage::write_json(&self.root.join("users.json"), &value)
    }

    fn write_codes(&self, codes: &[RegisterCode]) -> Result<(), ApiError> {
        let value = serde_json::to_value(CodeFile {
            codes: codes.to_vec(),
        })
        .map_err(|e| ApiError::bad(e.to_string()))?;
        crate::storage::write_json(&self.root.join("register-codes.json"), &value)
    }

    fn start_session(&self, user: &str) -> String {
        let token = crate::token();
        let mut sessions = self.lock_sessions();
        let now = Instant::now();
        sessions.retain(|_, s| s.expires > now);
        sessions.insert(
            token.clone(),
            Session {
                user: user.to_owned(),
                expires: now + Duration::from_secs(SESSION_SECS),
            },
        );
        token
    }

    fn session_user(&self, token: &str) -> Option<String> {
        self.lock_sessions()
            .get(token)
            .filter(|s| s.expires > Instant::now())
            .map(|s| s.user.clone())
    }

    fn drop_sessions(&self, user: &str) {
        self.lock_sessions().retain(|_, s| s.user != user);
    }
}

/// 读文件：还没有时给空内容（首次启动）
fn read_file(path: &std::path::Path) -> Result<Vec<u8>, ApiError> {
    match fs::read(path) {
        Ok(bytes) => Ok(bytes),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e.into()),
    }
}

fn session_cookie(token: &str) -> String {
    format!("{USER_COOKIE}={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age={SESSION_SECS}")
}

fn clear_cookie() -> String {
    format!("{USER_COOKIE}=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0")
}

fn not_found() -> ApiError {
    ApiError::new(404, "操作不存在")
}

/// /api/auth 的路由：注册、登录、登出、当前用户
pub fn api(app: &App, req: &Request, rest: &str) -> Result<Response, ApiError> {
    let text = |key: &str| -> Result<String, ApiError> {
        Ok(crate::routes::body(req)?[key]
            .as_str()
            .unwrap_or_default()
            .to_owned())
    };
    match (req.method.as_str(), rest) {
        ("POST", "/login") => {
            let (user, token) =
                Auth::login_with_lock(app, &req.peer_addr, &text("nickname")?, &text("password")?)?;
            Ok(Response::json(200, &user.public()).with_cookie(session_cookie(&token)))
        }
        ("POST", "/register") => {
            let (user, token) =
                app.auth
                    .register(&text("code")?, &text("nickname")?, &text("password")?)?;
            Ok(Response::json(200, &user.public()).with_cookie(session_cookie(&token)))
        }
        ("POST", "/logout") => {
            crate::routes::body(req)?;
            if let Some(token) = req.cookie(USER_COOKIE) {
                app.auth.logout(token);
            }
            Ok(Response::json(200, &json!({ "ok": true })).with_cookie(clear_cookie()))
        }
        ("GET", "/me") | ("HEAD", "/me") => {
            let user = app.auth.current(req)?;
            Ok(Response::json(200, &user.public()))
        }
        _ => Err(not_found()),
    }
}

/// /api/admin 的路由：用户管理与注册码。要求已登录且是管理员
pub fn admin_api(app: &App, req: &Request, rest: &str) -> Result<Response, ApiError> {
    let actor = app.auth.current(req)?;
    if !actor.admin {
        return Err(ApiError::new(403, "需要管理员权限"));
    }
    if rest == "/library" || rest.starts_with("/library/") {
        return crate::library::admin_api(app, req, rest);
    }
    // 登录锁定管理
    if rest == "/locks" || rest.starts_with("/locks/") {
        return match (req.method.as_str(), rest) {
            ("GET" | "HEAD", "/locks") => {
                let locks = app.login_guard.locks()?;
                Ok(Response::json(200, &json!({ "locks": locks })))
            }
            ("POST", "/locks/unlock") => {
                crate::routes::body(req)?;
                let body: Value = serde_json::from_slice(&req.body)
                    .map_err(|_| ApiError::bad("请求内容不是有效的 JSON"))?;
                let ip = body["ip"]
                    .as_str()
                    .ok_or_else(|| ApiError::bad("缺少 IP"))?;
                app.login_guard.unlock(ip)?;
                Ok(Response::json(200, &json!({ "ok": true })))
            }
            _ => Err(not_found()),
        };
    }
    let ok = || Ok(Response::json(200, &json!({ "ok": true })));
    match (req.method.as_str(), rest) {
        ("GET" | "HEAD", "/users") => {
            Ok(Response::json(200, &json!({ "users": app.auth.users()? })))
        }
        ("POST", "/users") => {
            let body = crate::routes::body(req)?;
            let nickname = body["nickname"]
                .as_str()
                .ok_or_else(|| ApiError::bad("缺少昵称"))?;
            let password = body["password"]
                .as_str()
                .ok_or_else(|| ApiError::bad("缺少口令"))?;
            let admin = body["admin"]
                .as_bool()
                .ok_or_else(|| ApiError::bad("缺少管理员标记"))?;
            Ok(Response::json(
                200,
                &app.auth.create_user(nickname, password, admin)?,
            ))
        }
        ("GET" | "HEAD", "/codes") => {
            Ok(Response::json(200, &json!({ "codes": app.auth.codes()? })))
        }
        ("POST", "/codes") => {
            crate::routes::body(req)?;
            Ok(Response::json(200, &app.auth.create_code()?))
        }
        ("POST", rest) => {
            let body = crate::routes::body(req)?;
            if let Some(rest) = rest.strip_prefix("/towns/") {
                // 给世界指派房主：房主自动成为成员（见 members.rs）
                let Some((id, action)) = rest.split_once('/') else {
                    return Err(not_found());
                };
                return match action {
                    "reset-world" => {
                        crate::routes::reset_world(app, id, &actor, &body)?;
                        ok()
                    }
                    // 指派房主；user_id 为 null 或空字符串时撤销房主、保留成员关系
                    "owner" => {
                        // 显式 null 或空字符串撤销房主；字段缺失是错误请求，不能当成撤销
                        match body.get("user_id") {
                            Some(Value::String(user_id)) if user_id.is_empty() => {
                                app.members.clear_owner(id)?
                            }
                            Some(Value::String(user_id)) => {
                                crate::members::assign_owner(app, id, user_id)?
                            }
                            Some(Value::Null) => app.members.clear_owner(id)?,
                            Some(_) => return Err(ApiError::bad("缺少用户编号")),
                            None => return Err(ApiError::bad("缺少用户编号")),
                        }
                        ok()
                    }
                    _ => Err(not_found()),
                };
            }
            let Some(rest) = rest.strip_prefix("/users/") else {
                return Err(not_found());
            };
            let Some((id, action)) = rest.split_once('/') else {
                return Err(not_found());
            };
            match action {
                "password" => {
                    app.auth.reset_password(
                        id,
                        body["password"]
                            .as_str()
                            .ok_or_else(|| ApiError::bad("缺少口令"))?,
                    )?;
                    ok()
                }
                "disabled" => {
                    let disabled = body["disabled"]
                        .as_bool()
                        .ok_or_else(|| ApiError::bad("缺少禁用状态"))?;
                    app.auth.set_disabled(id, disabled, &actor)?;
                    ok()
                }
                "admin" => {
                    let admin = body["admin"]
                        .as_bool()
                        .ok_or_else(|| ApiError::bad("缺少管理员标记"))?;
                    app.auth.set_admin(id, admin)?;
                    ok()
                }
                _ => Err(not_found()),
            }
        }
        ("DELETE", rest) => {
            crate::routes::body(req)?;
            if let Some(code) = rest
                .strip_prefix("/codes/")
                .filter(|code| !code.is_empty() && !code.contains('/'))
            {
                app.auth.delete_code(code)?;
                return ok();
            }
            let Some(id) = rest.strip_prefix("/users/").filter(|id| !id.contains('/')) else {
                return Err(not_found());
            };
            app.auth.delete(id, &actor)?;
            // 账号没了，成员关系与房主身份一起清掉；世界本身留着
            app.members.forget_user(id)?;
            // 新建的角色释放给 AI 继续生活，居民本身留在世界
            app.characters.forget_user(id)?;
            ok()
        }
        _ => Err(not_found()),
    }
}
