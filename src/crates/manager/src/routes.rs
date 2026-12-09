//! 接口与页面路由。
use crate::error::ApiError;
use crate::http::{Request, Response};
use crate::positions::positions;
use crate::storage::safe_id;
use crate::App;
use serde_json::{json, Value};
use std::fs;
use std::path::Path;

/// 会话口令放在这个 Cookie 里；应用壳先用口令打开 /__session 拿到它。
pub const SESSION_COOKIE: &str = "town_session";

pub fn handle(app: &App, req: &Request) -> Response {
    match dispatch(app, req) {
        Ok(response) => response,
        Err(e) => {
            if e.status >= 500 {
                eprintln!("[town-manager] {} {}: {}", req.method, req.path, e.message);
            }
            Response::json(e.status, &e.body())
        }
    }
}

fn dispatch(app: &App, req: &Request) -> Result<Response, ApiError> {
    let host = req.header("host").unwrap_or_default();
    if !allowed_host(app, host) {
        return Err(ApiError::new(403, "仅提供本机服务"));
    }
    if app.stopping() {
        return Err(ApiError::new(503, "应用正在退出"));
    }
    let path = req.path.as_str();
    let get = matches!(req.method.as_str(), "GET" | "HEAD");
    if path == "/__session" && get {
        return session(app, req);
    }
    if let Some(rest) = path.strip_prefix("/api/auth") {
        return crate::auth::api(app, req, rest);
    }
    if let Some(rest) = path.strip_prefix("/api/admin") {
        return crate::auth::admin_api(app, req, rest);
    }
    if let Some(rest) = path.strip_prefix("/api/worlds") {
        return crate::members::worlds_api(app, req, rest);
    }
    if let Some(rest) = path.strip_prefix("/api/towns") {
        if let Some(secret) = &app.options.session_secret {
            if req.cookie(SESSION_COOKIE) != Some(secret.as_str()) {
                return Err(ApiError::new(403, "无效的应用请求"));
            }
        }
        return api(app, req, rest, get);
    }
    if !get {
        return Err(ApiError::new(404, "操作不存在"));
    }
    if path == "/data/props/core/definitions.json" {
        let bytes = fs::read(app.storage.app.join("data/props/core/definitions.json"))?;
        return Ok(file_response(bytes, "application/json", "no-cache"));
    }
    // HTML 登录拦截：未登录访问首页/游戏页重定向到登录页
    if matches!(path, "" | "/index.html" | "/game.html") {
        if app.auth.current(req).is_err() {
            let next = if path.is_empty() {
                String::new()
            } else {
                format!("?next={}", path.replace('/', "%2F"))
            };
            return Ok(Response::redirect(&format!("/login.html{next}"), None));
        }
    }
    // 已登录访问登录页回到首页
    if path == "/login.html" && app.auth.current(req).is_ok() {
        return Ok(Response::redirect("/", None));
    }
    static_file(app, req, path)
}

/// 来源校验：本机地址始终允许；TOWN_ALLOWED_HOSTS 里的 Host 允许；`*` 允许任意 Host
/// （只用于明确信任反向代理的部署）。不看 X-Forwarded-Host，反代保留原始 Host 即可。
/// /world/ 的 WebSocket 升级在 HTTP 路由之前发生，也用它校验来源。
pub(crate) fn allowed_host(app: &App, host: &str) -> bool {
    let host = host.trim().to_ascii_lowercase();
    let name = crate::http::host_name(&host);
    if matches!(name, "127.0.0.1" | "localhost" | "::1") {
        return true;
    }
    app.options
        .allowed_hosts
        .iter()
        .any(|allowed| allowed == "*" || allowed == &host)
}

/// 应用壳带着口令打开这里，换到会话 Cookie 后回到首页；口令不再出现在页面地址里。
fn session(app: &App, req: &Request) -> Result<Response, ApiError> {
    let Some(secret) = &app.options.session_secret else {
        return Ok(Response::redirect("/", None));
    };
    if req.query.get("k") != Some(secret) {
        return Err(ApiError::new(403, "无效的应用请求"));
    }
    let next = req
        .query
        .get("next")
        .filter(|n| n.starts_with('/') && !n.starts_with("//"))
        .cloned()
        .unwrap_or_else(|| "/".into());
    let cookie = format!("{SESSION_COOKIE}={secret}; Path=/; HttpOnly; SameSite=Strict");
    Ok(Response::redirect(&next, Some(cookie)))
}

/// 写请求的公共头校验：应用自己的请求头加 JSON 内容类型，跨站表单带不上这两个头；
/// auth 与 admin 接口也用它
pub(crate) fn body(req: &Request) -> Result<Value, ApiError> {
    if req.header("x-town-client") != Some("1")
        || !req
            .header("content-type")
            .is_some_and(|t| t.starts_with("application/json"))
    {
        return Err(ApiError::new(403, "无效的应用请求"));
    }
    serde_json::from_slice(&req.body).map_err(|_| ApiError::bad("请求内容不是有效的 JSON"))
}

/// 服务器级接口（模型设置）：要求已登录且是管理员
fn require_admin(app: &App, req: &Request) -> Result<(), ApiError> {
    let user = app.auth.current(req)?;
    if !user.admin {
        return Err(ApiError::new(403, "需要管理员权限"));
    }
    Ok(())
}

/// 世界级管理接口（关闭、删除、重置）：要求管理员或该世界的房主
fn require_manager(app: &App, req: &Request, id: &str) -> Result<(), ApiError> {
    let user = app.auth.current(req)?;
    if !app.members.can_manage(id, &user)? {
        return Err(ApiError::new(403, "需要房主或管理员权限"));
    }
    Ok(())
}

fn api(app: &App, req: &Request, rest: &str, get: bool) -> Result<Response, ApiError> {
    let ok = |value: Value| Ok(Response::json(200, &value));
    // 服务器统一一套模型密钥（spec 4.9）：模型设置与内置模型的任何请求都只允许管理员
    if matches!(
        rest,
        "/models" | "/models/test" | "/models/list" | "/builtin-model"
    ) {
        require_admin(app, req)?;
    }
    match (get, rest) {
        (true, "/health") => {
            return ok(json!({
                "kind": "town-manager",
                "version": 1,
                "pid": std::process::id(),
                "source": app.storage.app.to_string_lossy(),
            }))
        }
        (true, "") => {
            let user = app.auth.current(req)?;
            // 管理员看得到服务器上的全部世界；普通玩家只看自己加入的（顺序和字段保持 storage.list 原样）
            let joined = (!user.admin)
                .then(|| app.members.joined(&user.id))
                .transpose()?;
            let owners = app.members.owners()?;
            let towns: Vec<Value> = app
                .storage
                .list()?
                .into_iter()
                .filter(|town| {
                    joined.as_ref().is_none_or(|joined| {
                        town["id"].as_str().is_some_and(|id| joined.contains(id))
                    })
                })
                .map(|mut town| {
                    let id = town["id"].as_str().unwrap_or_default().to_owned();
                    let owner = owners.get(&id).cloned().flatten();
                    let can_manage = user.admin || owner.as_deref() == Some(user.id.as_str());
                    town["owner"] = owner.map_or(Value::Null, Value::from);
                    town["canManage"] = Value::from(can_manage);
                    town["running"] = Value::from(app.hosts.is_running(&id));
                    town
                })
                .collect();
            return ok(json!({ "towns": towns }));
        }
        // 建镇需要管理员权限
        (true, "/options") => {
            let user = app.auth.current(req)?;
            if !user.admin {
                return Err(ApiError::new(403, "需要管理员权限"));
            }
            return ok(crate::creation::options(&app.config));
        }
        (false, "/parse") => {
            let user = app.auth.current(req)?;
            if !user.admin {
                return Err(ApiError::new(403, "需要管理员权限"));
            }
            return ok(crate::creation::parse(&app.config, &body(req)?)?);
        }
        (false, "/drafts") => {
            let user = app.auth.current(req)?;
            if !user.admin {
                return Err(ApiError::new(403, "需要管理员权限"));
            }
            return ok(app.drafts.put(&app.config, &body(req)?)?);
        }
        (false, "/save") => {
            let user = app.auth.current(req)?;
            if !user.admin {
                return Err(ApiError::new(403, "需要管理员权限"));
            }
            let saved = app.drafts.save(&app.storage, &body(req)?)?;
            // 新世界保存后默认房主是保存它的管理员；已有房主的世界重复保存不改房主
            if let Some(id) = saved["id"].as_str() {
                if let Err(e) = app.members.ensure_owner(id, &user) {
                    eprintln!("[town-manager] 设置世界 {id} 的默认房主失败：{}", e.message);
                }
                // 房主自动成为成员后生成长邀请码；失败不回滚已经保存的世界
                if let Err(e) = app.members.invite_code(id, &user) {
                    eprintln!("[town-manager] 生成世界 {id} 的邀请码失败：{}", e.message);
                }
            }
            return ok(saved);
        }
        (false, "/preview") => {
            return Err(ApiError::bad("请更新应用：建镇预览在页面里生成"));
        }
        // 首页「设定」的模型服务：读、存、连通测试。逻辑在 host::models，和世界进程的设定中心共用
        (true, "/models") => {
            return ok(host::models::read(&crate::creation::load_app(
                &app.config,
            )?)?)
        }
        (false, "/models") => {
            let app = crate::creation::load_app(&app.config)?;
            return ok(host::models::write(&app, &body(req)?)?);
        }
        (false, "/models/test") => {
            let app = crate::creation::load_app(&app.config)?;
            return ok(host::models::check(&app, &body(req)?)?);
        }
        (false, "/models/list") => {
            let app = crate::creation::load_app(&app.config)?;
            return ok(host::models::list(&app, &body(req)?)?);
        }
        // 内置模型的状态、看有没有新版本、下载暂停删除（host::builtin_store）
        (true, "/builtin-model") => {
            let config = crate::creation::load_app(&app.config)?;
            return ok(host::builtin_store::status(&config)?);
        }
        (false, "/builtin-model") => {
            let config = crate::creation::load_app(&app.config)?;
            let request = body(req)?;
            if request["action"] == "check" {
                return ok(host::builtin_store::check(&config)?);
            }
            let status = host::builtin_store::act(&config, &request)?;
            if request["action"] == "download" {
                app.downloads.ensure(&app.config);
            }
            return ok(status);
        }
        _ => {}
    }
    let mut parts = rest.trim_start_matches('/').splitn(2, '/');
    let (id, action) = (
        parts.next().unwrap_or_default(),
        parts.next().unwrap_or_default(),
    );
    let id = safe_id(id)?;
    match (get, action) {
        (true, "map") => {
            let map = app.storage.map(id)?;
            if req.query.get("hash").is_some_and(|h| *h != map.hash) {
                return Err(ApiError::bad("地图已变化，请返回小镇列表重新打开"));
            }
            Ok(Response::raw_json(map.bytes))
        }
        (false, "open") => {
            let user = app.auth.current(req)?;
            // 成员校验放在启动世界之前：没加入的玩家不能把别人的世界开起来
            if !app.members.can_view(id, &user)? {
                return Err(ApiError::new(403, "需要先加入这个世界"));
            }
            body(req)?;
            let _opening = app.opening();
            if app.stopping() {
                return Err(ApiError::new(503, "应用正在退出"));
            }
            let _serial = app.town_lock(id);
            let mut opened = app.hosts.open(&app.storage, id, &user)?;
            opened["canManage"] = json!(app.members.can_manage(id, &user)?);
            opened["admin"] = json!(user.admin);
            ok(opened)
        }
        (false, "close") => {
            let lease = body(req)?["lease"].as_str().map(str::to_owned);
            require_manager(app, req, id)?;
            let _serial = app.town_lock(id);
            // 带着打开凭证来关：之后又有页面打开过这个小镇（比如刷新），旧页面晚到的关闭不算数
            let superseded =
                lease.is_some_and(|lease| app.hosts.is_running(id) && !app.hosts.holds(id, &lease));
            if !superseded {
                app.hosts.close(id)?;
            }
            ok(json!({ "ok": true, "closed": !superseded }))
        }
        (false, "delete") => {
            body(req)?;
            require_manager(app, req, id)?;
            let _serial = app.town_lock(id);
            if !app.storage.can_delete(id) {
                return Err(ApiError::new(403, "内置地图不能删除"));
            }
            app.hosts.close(id)?;
            app.storage.remove(id, false)?;
            ok(json!({ "ok": true }))
        }
        (false, "reset") => {
            body(req)?;
            require_manager(app, req, id)?;
            let _serial = app.town_lock(id);
            if !id.starts_with("prefab-") {
                return Err(ApiError::new(403, "只有预制小镇能重新开始"));
            }
            app.hosts.close(id)?;
            app.storage.remove(id, true)?;
            ok(json!({ "ok": true }))
        }
        (false, "positions") => {
            let request = body(req)?;
            let _serial = app.town_lock(id);
            let map = app.storage.map(id)?;
            if request["map_hash"] != map.hash.as_str() {
                return Err(ApiError::bad("地图版本不匹配"));
            }
            let marks = positions(&app.storage.town(id)?, &map.document, &request["instances"])?;
            ok(json!({ "positions": marks }))
        }
        // 世界的邀请码与成员：房主或管理员才能看，接口要求已登录（见 members.rs）
        (true, "invite") => {
            let actor = app.auth.current(req)?;
            ok(app.members.invite_code(id, &actor)?)
        }
        // 玩家新建角色：登录、加入世界后从角色库挑一个（见 characters.rs）
        (true, "characters") => {
            let actor = app.auth.current(req)?;
            let _serial = app.town_lock(id);
            ok(crate::characters::list(app, id, &actor)?)
        }
        (false, "characters") => {
            let actor = app.auth.current(req)?;
            let request = body(req)?;
            let _serial = app.town_lock(id);
            ok(crate::characters::create(app, id, &actor, &request)?)
        }
        (false, "invite/reset") => {
            body(req)?;
            let actor = app.auth.current(req)?;
            ok(app.members.reset_invite(id, &actor)?)
        }
        (true, "members") => {
            let actor = app.auth.current(req)?;
            ok(app.members.listed(id, &actor)?)
        }
        (false, "members/remove") if req.method == "POST" => {
            let actor = app.auth.current(req)?;
            let request = body(req)?;
            let user = request["user_id"]
                .as_str()
                .filter(|id| !id.trim().is_empty())
                .ok_or_else(|| ApiError::bad("缺少用户编号"))?;
            let _serial = app.town_lock(id);
            app.members.remove(id, &actor, user, &app.auth)?;
            ok(json!({ "ok": true }))
        }
        _ => Err(ApiError::new(404, "操作不存在")),
    }
}

const IMMUTABLE: &str = "public, max-age=31536000, immutable";

/// 管理页沿用游戏内的存盘事务，不删地图、成员、邀请码和设备模型配置。
pub(crate) fn reset_world(
    app: &App,
    id: &str,
    actor: &crate::auth::User,
    body: &Value,
) -> Result<(), ApiError> {
    let id = safe_id(id)?;
    let _opening = app.opening();
    if app.stopping() {
        return Err(ApiError::new(503, "应用正在退出"));
    }
    let _serial = app.town_lock(id);
    let map = app.storage.map(id)?;
    let (name, _, _) = app.storage.labels(id, &map.document);
    if body["town_name"].as_str().map(str::trim) != Some(name.as_str()) {
        return Err(ApiError::bad("请输入当前小镇名确认重置"));
    }
    let was_running = app.hosts.is_running(id);
    if !was_running {
        app.hosts.open(&app.storage, id, actor)?;
    }
    let result = (|| {
        let endpoint = app
            .hosts
            .endpoint(id)
            .ok_or_else(|| ApiError::bad("无法连接世界服务"))?;
        let request_id = crate::token();
        app.characters.reset(id, || {
            let reply = crate::ws::query(
                &endpoint,
                Some(&json!({ "type": "reset_world", "request_id": request_id })),
                |message| {
                    message["request_id"] == request_id.as_str()
                        && matches!(
                            message["type"].as_str(),
                            Some("world_settings_saved" | "error")
                        )
                },
            )
            .map_err(|error| (error, false))?;
            if reply["type"] == "error" || reply["ok"] != true {
                return Err((
                    ApiError::bad(reply["message"].as_str().unwrap_or("世界重置失败")),
                    true,
                ));
            }
            Ok(())
        })
    })();
    // 为管理操作临时打开的世界，失败时也要释放运行槽，不继续在后台推进。
    let closed = if was_running {
        Ok(())
    } else {
        app.hosts.close(id)
    };
    match (result, closed) {
        (Err(error), Err(close)) => Err(ApiError::new(
            error.status,
            format!(
                "{}；临时世界关闭失败，仍可能占用运行槽：{}",
                error.message, close.message
            ),
        )),
        (result, Ok(())) => result,
        (Ok(()), Err(close)) => Err(ApiError::new(
            close.status,
            format!(
                "世界已重置并暂停，但临时世界关闭失败，仍占用运行槽：{}",
                close.message
            ),
        )),
    }
}

fn content_type(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
    {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "svg" => "image/svg+xml",
        "json" => "application/json",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "m4a" => "audio/mp4",
        "mp3" => "audio/mpeg",
        "ogg" => "audio/ogg",
        "woff2" => "font/woff2",
        "wasm" => "application/wasm",
        _ => "application/octet-stream",
    }
}

fn file_response(body: Vec<u8>, content_type: &str, cache: &str) -> Response {
    Response {
        status: 200,
        headers: vec![
            ("Content-Type".into(), content_type.into()),
            ("Cache-Control".into(), cache.into()),
            ("Accept-Ranges".into(), "bytes".into()),
        ],
        body,
    }
}

/// 前端构建产物：首页、游戏页与 assets/ 下的文件。音频按 Range 分段返回。
fn static_file(app: &App, req: &Request, path: &str) -> Result<Response, ApiError> {
    let name = match path {
        "" | "/index.html" => "index.html",
        "/game.html" => "game.html",
        "/login.html" => "login.html",
        other => other
            .strip_prefix("/assets/")
            .filter(|f| {
                !f.is_empty()
                    && f.chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
                    && !f.starts_with('.')
            })
            .map(|_| other.trim_start_matches('/'))
            .ok_or_else(|| ApiError::new(404, "操作不存在"))?,
    };
    let full = app.options.web.join(name);
    let bytes = fs::read(&full).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => ApiError::new(404, "页面不存在，请先构建前端"),
        _ => ApiError::from(e),
    })?;
    let cache = if name.ends_with(".html") {
        "no-store"
    } else {
        IMMUTABLE
    };
    let kind = content_type(&full);
    if let Some(range) = req.header("range").and_then(|r| r.strip_prefix("bytes=")) {
        return Ok(partial(bytes, kind, cache, range));
    }
    Ok(file_response(bytes, kind, cache))
}

/// 单段 Range：`a-b`、`a-` 或 `-n`。
fn partial(bytes: Vec<u8>, kind: &str, cache: &str, range: &str) -> Response {
    let len = bytes.len();
    let (start, end) = match range.split_once('-') {
        Some(("", n)) => match n.parse::<usize>() {
            Ok(n) if n > 0 => (len.saturating_sub(n), len.saturating_sub(1)),
            _ => (len, 0),
        },
        Some((a, b)) => {
            let start = a.parse::<usize>().unwrap_or(len);
            let end = b.parse::<usize>().unwrap_or(len.saturating_sub(1));
            (start, end.min(len.saturating_sub(1)))
        }
        None => (len, 0),
    };
    if start >= len || start > end {
        return Response {
            status: 416,
            headers: vec![("Content-Range".into(), format!("bytes */{len}"))],
            body: Vec::new(),
        };
    }
    let mut response = file_response(bytes[start..=end].to_vec(), kind, cache);
    response.status = 206;
    response
        .headers
        .push(("Content-Range".into(), format!("bytes {start}-{end}/{len}")));
    response
}
