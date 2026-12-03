## commits
3b99dbaa T4.6 鐧诲綍椤典笌澶辫触閿佸畾锛氱嫭绔嬬櫥褰曢〉銆丠TML 鎷︽埅銆両P 澶辫触閿佸畾 5 娆?99 澶┿€佺鐞嗗憳瑙ｉ攣

## stat
 src/crates/manager/src/auth.rs                     |  56 +++-
 src/crates/manager/src/http.rs                     |   4 +
 src/crates/manager/src/lib.rs                      |  37 ++-
 src/crates/manager/src/login_guard.rs              | 162 +++++++++++
 src/crates/manager/src/routes.rs                   |  16 ++
 src/crates/manager/tests/common/mod.rs             |   2 +
 src/crates/manager/tests/http.rs                   | 309 ++++++++++++++++++++-
 src/frontend/town-2d/login.html                    |  11 +
 src/frontend/town-2d/src/launcher/admin.ts         |  56 +++-
 src/frontend/town-2d/src/loginEntry.ts             | 121 ++++++++
 src/frontend/town-2d/vite.config.ts                |   2 +-
 src/frontend/town-shared/tests/login-lock.test.mjs |  25 ++
 12 files changed, 792 insertions(+), 9 deletions(-)

## diff
diff --git a/src/crates/manager/src/auth.rs b/src/crates/manager/src/auth.rs
index c06c7380..6d1d6d99 100644
--- a/src/crates/manager/src/auth.rs
+++ b/src/crates/manager/src/auth.rs
@@ -223,33 +223,64 @@ impl Auth {
                     admin.disabled = false;
                 }
                 None => users.push(User::create(&user, &password, true)?),
             }
             Ok(((), true))
         })
     }
 
     /// 鐧诲綍鎴愬姛杩斿洖鐢ㄦ埛涓庝細璇?token锛涙樀绉版垨鍙ｄ护閿欍€佽处鍙疯绂佺敤閮界粰鍚屼竴鍙ユ彁绀恒€?     /// 璐﹀彿涓嶅瓨鍦ㄤ篃璧颁竴閬嶅搱甯岋紝鍝嶅簲鏃堕棿涓嶆硠闇茶处鍙锋槸鍚﹀瓨鍦ㄣ€?-    pub fn login(&self, nickname: &str, password: &str) -> Result<(User, String), ApiError> {
+    /// ip 鐢ㄤ簬鐧诲綍澶辫触閿佸畾妫€鏌ヤ笌璁板綍銆?+    pub fn login(
+        &self,
+        _ip: &str,
+        nickname: &str,
+        password: &str,
+    ) -> Result<(User, String), ApiError> {
         let users = self.read_users()?;
         let Some(user) = users.iter().find(|u| u.nickname == nickname) else {
             let _ = hash_password(password, &[0u8; SALT_BYTES]);
             return Err(ApiError::new(401, "鏄电О鎴栧彛浠ら敊璇?));
         };
         if user.disabled || !verify_password(password, user) {
             return Err(ApiError::new(401, "鏄电О鎴栧彛浠ら敊璇?));
         }
         let token = self.start_session(&user.id);
         Ok((user.clone(), token))
     }
 
+    /// 鐧诲綍锛屽甫 IP 閿佸畾妫€鏌ャ€傚厛鏌ラ攣锛屽啀楠屽彛浠わ紝鏈€鍚庤褰曟垚鍔熸垨澶辫触
+    pub fn login_with_lock(
+        app: &App,
+        ip: &str,
+        nickname: &str,
+        password: &str,
+    ) -> Result<(User, String), ApiError> {
+        // 鍏堟煡閿佸畾锛氳嫢宸查攣瀹氱洿鎺ヨ繑鍥?429锛屼笉鎵ц鍝堝笇
+        app.login_guard.check(ip)?;
+        match app.auth.login(ip, nickname, password) {
+            Ok((user, token)) => {
+                app.login_guard.record_success(ip)?;
+                Ok((user, token))
+            }
+            Err(e) => {
+                if e.status == 401 {
+                    app.login_guard.record_failure(ip)?;
+                    // 鍐嶆煡涓€娆★細鍒氭墠鐨勫け璐ユ伆濂借Е鍙戦攣瀹?+                    app.login_guard.check(ip)?;
+                }
+                Err(e)
+            }
+        }
+    }
+
     /// 鍑敞鍐岀爜娉ㄥ唽锛氱爜涓€娆℃€т娇鐢紝鏄电О鍏ㄥ眬鍞竴锛涙敞鍐屽嵆鐧诲綍
     pub fn register(
         &self,
         code: &str,
         nickname: &str,
         password: &str,
     ) -> Result<(User, String), ApiError> {
         validate_nickname(nickname)?;
         validate_password(password)?;
         let user = self.edit(|users, codes| {
@@ -512,21 +543,22 @@ fn not_found() -> ApiError {
 /// /api/auth 鐨勮矾鐢憋細娉ㄥ唽銆佺櫥褰曘€佺櫥鍑恒€佸綋鍓嶇敤鎴? pub fn api(app: &App, req: &Request, rest: &str) -> Result<Response, ApiError> {
     let text = |key: &str| -> Result<String, ApiError> {
         Ok(crate::routes::body(req)?[key]
             .as_str()
             .unwrap_or_default()
             .to_owned())
     };
     match (req.method.as_str(), rest) {
         ("POST", "/login") => {
-            let (user, token) = app.auth.login(&text("nickname")?, &text("password")?)?;
+            let (user, token) =
+                Auth::login_with_lock(app, &req.peer_addr, &text("nickname")?, &text("password")?)?;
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
@@ -545,20 +577,40 @@ pub fn api(app: &App, req: &Request, rest: &str) -> Result<Response, ApiError> {
 
 /// /api/admin 鐨勮矾鐢憋細鐢ㄦ埛绠＄悊涓庢敞鍐岀爜銆傝姹傚凡鐧诲綍涓旀槸绠＄悊鍛? pub fn admin_api(app: &App, req: &Request, rest: &str) -> Result<Response, ApiError> {
     let actor = app.auth.current(req)?;
     if !actor.admin {
         return Err(ApiError::new(403, "闇€瑕佺鐞嗗憳鏉冮檺"));
     }
     if rest == "/library" || rest.starts_with("/library/") {
         return crate::library::admin_api(app, req, rest);
     }
+    // 鐧诲綍閿佸畾绠＄悊
+    if rest == "/locks" || rest.starts_with("/locks/") {
+        return match (req.method.as_str(), rest) {
+            ("GET" | "HEAD", "/locks") => {
+                let locks = app.login_guard.locks()?;
+                Ok(Response::json(200, &json!({ "locks": locks })))
+            }
+            ("POST", "/locks/unlock") => {
+                crate::routes::body(req)?;
+                let body: Value = serde_json::from_slice(&req.body)
+                    .map_err(|_| ApiError::bad("璇锋眰鍐呭涓嶆槸鏈夋晥鐨?JSON"))?;
+                let ip = body["ip"]
+                    .as_str()
+                    .ok_or_else(|| ApiError::bad("缂哄皯 IP"))?;
+                app.login_guard.unlock(ip)?;
+                Ok(Response::json(200, &json!({ "ok": true })))
+            }
+            _ => Err(not_found()),
+        };
+    }
     let ok = || Ok(Response::json(200, &json!({ "ok": true })));
     match (req.method.as_str(), rest) {
         ("GET" | "HEAD", "/users") => {
             Ok(Response::json(200, &json!({ "users": app.auth.users()? })))
         }
         ("GET" | "HEAD", "/codes") => {
             Ok(Response::json(200, &json!({ "codes": app.auth.codes()? })))
         }
         ("POST", "/codes") => {
             crate::routes::body(req)?;
diff --git a/src/crates/manager/src/http.rs b/src/crates/manager/src/http.rs
index 95e603b8..0f463228 100644
--- a/src/crates/manager/src/http.rs
+++ b/src/crates/manager/src/http.rs
@@ -9,20 +9,22 @@ const MAX_HEAD: usize = 64 * 1024;
 pub const MAX_BODY: usize = 16_000_000;
 
 pub struct Request {
     pub method: String,
     /// 瑙ｇ爜鍚庣殑璺緞锛屽幓鎺夋湯灏剧殑 `/`锛涙牴璺緞鏄┖涓层€?     pub path: String,
     pub query: HashMap<String, String>,
     /// 澶村悕涓€寰嬪皬鍐欍€?     pub headers: HashMap<String, String>,
     pub body: Vec<u8>,
+    /// TCP 瀵圭鍦板潃锛屾垨鍙椾俊浠ｇ悊浼犵殑 X-Real-IP
+    pub peer_addr: String,
 }
 
 impl Request {
     pub fn header(&self, name: &str) -> Option<&str> {
         self.headers.get(name).map(String::as_str)
     }
 
     pub fn cookie(&self, name: &str) -> Option<&str> {
         self.header("cookie")?.split(';').find_map(|part| {
             let (k, v) = part.trim().split_once('=')?;
@@ -141,20 +143,21 @@ pub fn read_request(stream: &mut TcpStream) -> io::Result<Option<Request>> {
             let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
             (decode(k, true), decode(v, true))
         })
         .collect();
     Ok(Some(Request {
         method,
         path,
         query,
         headers,
         body,
+        peer_addr: String::new(),
     }))
 }
 
 pub fn write_response(
     stream: &mut TcpStream,
     response: &Response,
     head_only: bool,
 ) -> io::Result<()> {
     let mut head = format!(
         "HTTP/1.1 {} {}\r\n",
@@ -215,16 +218,17 @@ fn reason(status: u16) -> &'static str {
         200 => "OK",
         206 => "Partial Content",
         302 => "Found",
         400 => "Bad Request",
         401 => "Unauthorized",
         403 => "Forbidden",
         404 => "Not Found",
         409 => "Conflict",
         413 => "Payload Too Large",
         416 => "Range Not Satisfiable",
+        429 => "Too Many Requests",
         501 => "Not Implemented",
         502 => "Bad Gateway",
         503 => "Service Unavailable",
         _ => "Error",
     }
 }
diff --git a/src/crates/manager/src/lib.rs b/src/crates/manager/src/lib.rs
index 9205da2f..536e1b52 100644
--- a/src/crates/manager/src/lib.rs
+++ b/src/crates/manager/src/lib.rs
@@ -1,20 +1,21 @@
 //! 鏈満灏忛晣绠＄悊鏈嶅姟锛氶〉闈€佸皬闀囧垪琛ㄣ€佹寜闇€鍚姩涓栫晫杩涚▼銆傚彧鏈夎繖涓€浠斤細瀹夊崜銆乵ac銆乄indows 鐨勫簲鐢ㄥ３鍚姩瀹冿紝
 //! 鐢佃剳涓?pnpm dev / preview 涔熸槸瀹冿紙scripts/start-client.mjs锛夈€傚缓闀囩殑鐢熸垚鍣ㄥ湪缃戦〉閲岃窇锛岃繖閲屾牎楠屾垚鍝併€佷繚瀛樸€? mod auth;
 mod builtin;
 mod characters;
 mod creation;
 pub mod error;
 mod hosts;
 pub mod http;
 mod library;
+mod login_guard;
 mod members;
 mod positions;
 mod routes;
 pub mod storage;
 mod ws;
 
 use error::ApiError;
 use hosts::Hosts;
 use rand::RngCore;
 use serde_json::json;
@@ -38,20 +39,22 @@ pub struct Options {
     /// 鐩戝惉鍦板潃锛歍OWN_BIND锛岄粯璁ゅ彧鐩戝惉鏈満锛涘眬鍩熺綉璁块棶璁?0.0.0.0銆?     pub bind: String,
     /// 鍏佽鐨勬潵婧?Host锛歍OWN_ALLOWED_HOSTS锛岄€楀彿鍒嗛殧锛涚┖琛ㄧず鍙厑璁告湰鏈恒€?     pub allowed_hosts: Vec<String>,
     pub ready_file: Option<PathBuf>,
     /// 璁句簡鍙ｄ护鏃讹紝鎺ュ彛鍙甯︿細璇?Cookie 鐨勮姹傦紙鍚屾満鍏朵粬搴旂敤涔熻兘杩?127.0.0.1锛夈€?     pub session_secret: Option<String>,
     pub max_running: usize,
     pub mock_llm: bool,
     pub stop_on_stdin_close: bool,
+    /// TOWN_TRUSTED_PROXY=1 鏃朵俊浠诲洖鐜潵婧愮殑 X-Real-IP
+    pub trusted_proxy: bool,
 }
 
 const USAGE: &str = "town-manager --root <鏁版嵁鐩綍> --app <搴旂敤鏁版嵁鐩綍> --web <鍓嶇鏋勫缓鐩綍> \
 --host-bin <host> [--port 0] [--ready-file 璺緞] [--session-secret 鍙ｄ护] [--max-running 1] \
 [--mock-llm] [--stop-on-stdin-close]";
 
 impl Options {
     pub fn parse(args: impl Iterator<Item = String>) -> Result<Self, String> {
         let mut values: HashMap<String, String> = HashMap::new();
         let mut flags = Vec::new();
@@ -97,20 +100,21 @@ impl Options {
                 })
                 .unwrap_or_default(),
             ready_file: values
                 .get("--ready-file")
                 .map(|p| std::path::absolute(p).unwrap_or_else(|_| PathBuf::from(p))),
             session_secret: values.get("--session-secret").cloned(),
             // 鍚屾椂鍙繍琛屼竴涓皬闀囷細閫€鍑哄氨淇濆瓨鍏抽棴锛岃繘鍙︿竴涓皬闀囨椂鍏堝叧鎺夎繕寮€鐫€鐨勯偅涓?             max_running: number("--max-running", 1)?.max(1),
             mock_llm: flags.iter().any(|f| f == "--mock-llm"),
             stop_on_stdin_close: flags.iter().any(|f| f == "--stop-on-stdin-close"),
+            trusted_proxy: env_value("TOWN_TRUSTED_PROXY").is_some_and(|v| v == "1"),
         })
     }
 }
 
 /// 鐜鍙橀噺锛涙病璁剧疆鎴栧彧鏈夌┖鐧芥椂褰撲綔娌¤缃€? fn env_value(name: &str) -> Option<String> {
     std::env::var(name)
         .ok()
         .filter(|value| !value.trim().is_empty())
 }
@@ -130,20 +134,22 @@ pub struct App {
     characters: characters::Characters,
     /// 鐢ㄦ埛鐩綍閲岀殑搴旂敤閰嶇疆锛堟ā鍨嬫湇鍔°€佸瘑閽ャ€侀亾鍏峰簱璺緞锛夛紝寤洪晣鏃惰
     config: std::path::PathBuf,
     drafts: creation::Drafts,
     /// 鍐呯疆妯″瀷鐨勪笅杞界嚎绋?     downloads: builtin::Downloads,
     /// 琚尋鎺夌殑灏忛晣 鈫?鎸ゆ帀瀹冪殑灏忛晣锛氬彟涓€涓〉闈㈣繘浜嗗埆鐨勫皬闀囨椂锛岃繖涓〉闈㈡柇绾垮悗涓嶈嚜鍔ㄦ姠鍥炴潵
     displaced: std::sync::Mutex<std::collections::BTreeMap<String, String>>,
     /// 鎵撳紑灏忛晣涓€涓帴涓€涓湴鍔烇紝瑙?opening()
     opening: Mutex<()>,
+    /// 鐧诲綍澶辫触鎸?IP 閿佸畾锛堣 login_guard.rs锛?+    pub login_guard: login_guard::LoginGuard,
 }
 
 impl App {
     fn stopping(&self) -> bool {
         host::process::stopping()
     }
 
     /// 瑕佽繘鐨勫皬闀囨病鍦ㄨ繍琛屻€佽€屽悓鏃惰繍琛岀殑灏忛晣宸茬粡璺戞弧锛氬厛淇濆瓨骞跺叧鎺夋渶涔呮病浜鸿繘杩囩殑锛岃吘鍑轰綅缃€?     /// 鎵嬫満涓婂彧璺戜竴涓皬闀囷紝杩涘彟涓€涓氨绛変簬鎹㈣繃鍘伙紝涓嶇敤鐜╁鑷繁鍘诲叧銆?     fn make_room(&self, id: &str) -> Result<(), ApiError> {
@@ -312,34 +318,36 @@ fn serve(options: Options, storage: Storage) -> Result<(), String> {
             "bind": options.bind,
         });
         host::persistence::atomic_write(ready, ready_json.to_string().as_bytes())
             .map_err(|e| e.to_string())?;
     }
     println!(
         "[town-manager] http://{}:{port} 路 {}",
         options.bind,
         options.root.display()
     );
+    let login_guard = login_guard::LoginGuard::new(options.root.clone());
     let app = Arc::new(App {
         options,
         storage,
         hosts,
         town_locks: TownLocks::default(),
         auth,
         members,
         library,
         characters,
         config,
         drafts: creation::Drafts::default(),
         downloads: builtin::Downloads::default(),
         displaced: Default::default(),
         opening: Mutex::new(()),
+        login_guard,
     });
     while !host::process::stopping() {
         match listener.accept() {
             Ok((stream, _)) => {
                 let app = app.clone();
                 std::thread::spawn(move || connection(&app, stream));
             }
             Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                 std::thread::sleep(Duration::from_millis(30));
             }
@@ -359,26 +367,53 @@ fn serve(options: Options, storage: Storage) -> Result<(), String> {
         println!("[town-manager] 宸蹭繚瀛樺苟閫€鍑?);
         Ok(())
     } else {
         Err(failed.join("锛?))
     }
 }
 
 fn connection(app: &App, mut stream: TcpStream) {
     let _ = stream.set_nonblocking(false);
     let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
-    let request = match http::read_request(&mut stream) {
+    // TCP 瀵圭鍦板潃
+    let peer = stream
+        .peer_addr()
+        .map(|a| a.ip().to_string())
+        .unwrap_or_else(|_| "unknown".into());
+    let mut request = match http::read_request(&mut stream) {
         Ok(Some(request)) => request,
         Ok(None) => return,
         Err(e) => {
             let error = ApiError::new(413, e.to_string());
             let _ = http::write_response(
                 &mut stream,
                 &http::Response::json(413, &error.body()),
                 false,
             );
             return;
         }
     };
+    // 鍙栫湡瀹?IP锛氶粯璁ょ敤 TCP 瀵圭鍦板潃锛涗俊浠讳唬鐞嗘椂鍥炵幆鏉ユ簮鍙?X-Real-IP
+    request.peer_addr = if app.options.trusted_proxy {
+        let peer_loopback = peer
+            .parse::<std::net::IpAddr>()
+            .is_ok_and(|ip| ip.is_loopback());
+        if peer_loopback {
+            if let Some(real) = request.header("x-real-ip") {
+                let real = real.trim();
+                if real.parse::<std::net::IpAddr>().is_ok() {
+                    real.to_string()
+                } else {
+                    peer
+                }
+            } else {
+                peer
+            }
+        } else {
+            peer
+        }
+    } else {
+        peer
+    };
     let response = routes::handle(app, &request);
     let _ = http::write_response(&mut stream, &response, request.method == "HEAD");
 }
diff --git a/src/crates/manager/src/login_guard.rs b/src/crates/manager/src/login_guard.rs
new file mode 100644
index 00000000..4b6b8149
--- /dev/null
+++ b/src/crates/manager/src/login_guard.rs
@@ -0,0 +1,162 @@
+//! 鐧诲綍澶辫触鎸?IP 閿佸畾锛氬悓涓€ IP 杩炵画 5 娆″け璐ラ攣瀹?99 澶╋紝鎴愬姛娓呴浂銆?+//! 閿佸畾鐘舵€佹寔涔呭寲鍒?<root>/login-locks.json锛岃鍙栨椂娓呯悊宸茶繃鏈熻褰曘€?+use crate::error::ApiError;
+use serde_json::json;
+use std::collections::HashMap;
+use std::net::IpAddr;
+use std::path::PathBuf;
+use std::sync::Mutex;
+use std::time::{SystemTime, UNIX_EPOCH};
+
+/// 99 澶╋紙绉掞級
+const LOCK_SECS: u64 = 99 * 24 * 3600;
+/// 杩炵画澶辫触澶氬皯娆″悗閿佸畾
+const LOCK_THRESHOLD: u32 = 5;
+
+fn unix_now() -> u64 {
+    SystemTime::now()
+        .duration_since(UNIX_EPOCH)
+        .map(|d| d.as_secs())
+        .unwrap_or(0)
+}
+
+#[derive(Clone, serde::Serialize, serde::Deserialize)]
+struct LockRecord {
+    failures: u32,
+    locked_until: Option<u64>,
+}
+
+#[derive(Default, serde::Serialize, serde::Deserialize)]
+struct LockFile {
+    locks: HashMap<String, LockRecord>,
+}
+
+pub struct LoginGuard {
+    root: PathBuf,
+    records: Mutex<HashMap<String, LockRecord>>,
+}
+
+impl LoginGuard {
+    pub fn new(root: PathBuf) -> Self {
+        let guard = Self {
+            root,
+            records: Mutex::new(HashMap::new()),
+        };
+        let _ = guard.load();
+        guard
+    }
+
+    /// 褰掍竴鍖?IP锛欼Pv4 鏄犲皠鐨?IPv6 鎸?IPv4 璁板綍
+    fn normalize(ip: &str) -> String {
+        match ip.parse::<IpAddr>() {
+            Ok(IpAddr::V6(v6)) => {
+                if let Some(v4) = v6.to_ipv4_mapped() {
+                    return v4.to_string();
+                }
+                ip.to_string()
+            }
+            _ => ip.to_string(),
+        }
+    }
+
+    fn load(&self) -> Result<(), ApiError> {
+        let path = self.root.join("login-locks.json");
+        let bytes = match std::fs::read(&path) {
+            Ok(b) => b,
+            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
+            Err(e) => return Err(ApiError::from(e)),
+        };
+        if bytes.is_empty() {
+            return Ok(());
+        }
+        let file: LockFile = serde_json::from_slice(&bytes)
+            .map_err(|e| ApiError::bad(format!("閿佸畾鏁版嵁鏃犳硶瑙ｆ瀽锛歿e}")))?;
+        let now = unix_now();
+        let mut records = self.records.lock().unwrap();
+        for (ip, record) in file.locks {
+            // 娓呯悊宸茶繃鏈熻褰曪細閿佸畾鏈熷凡杩囩殑娓呴浂
+            if record.locked_until.is_some_and(|t| t <= now) {
+                continue;
+            }
+            records.insert(ip, record);
+        }
+        Ok(())
+    }
+
+    fn save(&self) -> Result<(), ApiError> {
+        let records = self.records.lock().unwrap();
+        let locks: HashMap<String, LockRecord> = records.clone();
+        let file = LockFile { locks };
+        let value = serde_json::to_value(&file).map_err(|e| ApiError::bad(e.to_string()))?;
+        crate::storage::write_json(&self.root.join("login-locks.json"), &value)
+    }
+
+    /// 妫€鏌?IP 鏄惁琚攣瀹氥€傝繑鍥?None 琛ㄧず鏈攣瀹氾紝Some 杩斿洖閿佸畾鍓╀綑鎻忚堪
+    pub fn check(&self, ip: &str) -> Result<(), ApiError> {
+        let ip = Self::normalize(ip);
+        let records = self.records.lock().unwrap();
+        if let Some(record) = records.get(&ip) {
+            if let Some(until) = record.locked_until {
+                let now = unix_now();
+                if now < until {
+                    return Err(ApiError::new(
+                        429,
+                        "鐧诲綍澶辫触娆℃暟杩囧锛岃 IP 宸茶閿佸畾锛岃鑱旂郴绠＄悊鍛樿В閿?,
+                    ));
+                }
+            }
+        }
+        Ok(())
+    }
+
+    /// 璁板綍涓€娆＄櫥褰曞け璐ャ€傝繑鍥炴槸鍚﹁Е鍙戜簡閿佸畾
+    pub fn record_failure(&self, ip: &str) -> Result<(), ApiError> {
+        let ip = Self::normalize(ip);
+        let mut records = self.records.lock().unwrap();
+        let entry = records.entry(ip.clone()).or_insert(LockRecord {
+            failures: 0,
+            locked_until: None,
+        });
+        entry.failures += 1;
+        if entry.failures >= LOCK_THRESHOLD {
+            entry.locked_until = Some(unix_now() + LOCK_SECS);
+        }
+        drop(records);
+        self.save()
+    }
+
+    /// 鐧诲綍鎴愬姛锛屾竻闆惰 IP 鐨勫け璐ヨ褰?+    pub fn record_success(&self, ip: &str) -> Result<(), ApiError> {
+        let ip = Self::normalize(ip);
+        let mut records = self.records.lock().unwrap();
+        records.remove(&ip);
+        drop(records);
+        self.save()
+    }
+
+    /// 绠＄悊鍛樻煡鐪嬪叏閮ㄩ攣瀹氳褰曪紙鍚湭杈鹃槇鍊肩殑澶辫触璁℃暟锛?+    pub fn locks(&self) -> Result<Vec<serde_json::Value>, ApiError> {
+        let records = self.records.lock().unwrap();
+        let mut items: Vec<_> = records
+            .iter()
+            .map(|(ip, r)| {
+                json!({
+                    "ip": ip,
+                    "failures": r.failures,
+                    "locked_until": r.locked_until.unwrap_or(0),
+                })
+            })
+            .collect();
+        items.sort_by(|a, b| a["ip"].as_str().cmp(&b["ip"].as_str()));
+        Ok(items)
+    }
+
+    /// 绠＄悊鍛樿В閿佹寚瀹?IP
+    pub fn unlock(&self, ip: &str) -> Result<(), ApiError> {
+        let ip = Self::normalize(ip);
+        let mut records = self.records.lock().unwrap();
+        records.remove(&ip);
+        drop(records);
+        self.save()
+    }
+}
diff --git a/src/crates/manager/src/routes.rs b/src/crates/manager/src/routes.rs
index 4a8d049b..6b175e21 100644
--- a/src/crates/manager/src/routes.rs
+++ b/src/crates/manager/src/routes.rs
@@ -53,20 +53,35 @@ fn dispatch(app: &App, req: &Request) -> Result<Response, ApiError> {
         }
         return api(app, req, rest, get);
     }
     if !get {
         return Err(ApiError::new(404, "鎿嶄綔涓嶅瓨鍦?));
     }
     if path == "/data/props/core/definitions.json" {
         let bytes = fs::read(app.storage.app.join("data/props/core/definitions.json"))?;
         return Ok(file_response(bytes, "application/json", "no-cache"));
     }
+    // HTML 鐧诲綍鎷︽埅锛氭湭鐧诲綍璁块棶棣栭〉/娓告垙椤甸噸瀹氬悜鍒扮櫥褰曢〉
+    if matches!(path, "" | "/index.html" | "/game.html") {
+        if app.auth.current(req).is_err() {
+            let next = if path.is_empty() {
+                String::new()
+            } else {
+                format!("?next={}", path.replace('/', "%2F"))
+            };
+            return Ok(Response::redirect(&format!("/login.html{next}"), None));
+        }
+    }
+    // 宸茬櫥褰曡闂櫥褰曢〉鍥炲埌棣栭〉
+    if path == "/login.html" && app.auth.current(req).is_ok() {
+        return Ok(Response::redirect("/", None));
+    }
     static_file(app, req, path)
 }
 
 /// 鏉ユ簮鏍￠獙锛氭湰鏈哄湴鍧€濮嬬粓鍏佽锛汿OWN_ALLOWED_HOSTS 閲岀殑 Host 鍏佽锛沗*` 鍏佽浠绘剰 Host
 /// 锛堝彧鐢ㄤ簬鏄庣‘淇′换鍙嶅悜浠ｇ悊鐨勯儴缃诧級銆備笉鐪?X-Forwarded-Host锛屽弽浠ｄ繚鐣欏師濮?Host 鍗冲彲銆? fn allowed_host(app: &App, host: &str) -> bool {
     let host = host.trim().to_ascii_lowercase();
     let name = crate::http::host_name(&host);
     if matches!(name, "127.0.0.1" | "localhost" | "::1") {
         return true;
@@ -388,20 +403,21 @@ fn file_response(body: Vec<u8>, content_type: &str, cache: &str) -> Response {
         ],
         body,
     }
 }
 
 /// 鍓嶇鏋勫缓浜х墿锛氶椤点€佹父鎴忛〉涓?assets/ 涓嬬殑鏂囦欢銆傞煶棰戞寜 Range 鍒嗘杩斿洖銆? fn static_file(app: &App, req: &Request, path: &str) -> Result<Response, ApiError> {
     let name = match path {
         "" | "/index.html" => "index.html",
         "/game.html" => "game.html",
+        "/login.html" => "login.html",
         other => other
             .strip_prefix("/assets/")
             .filter(|f| {
                 !f.is_empty()
                     && f.chars()
                         .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
                     && !f.starts_with('.')
             })
             .map(|_| other.trim_start_matches('/'))
             .ok_or_else(|| ApiError::new(404, "鎿嶄綔涓嶅瓨鍦?))?,
diff --git a/src/crates/manager/tests/common/mod.rs b/src/crates/manager/tests/common/mod.rs
index 3f7ecec8..f298fbdb 100644
--- a/src/crates/manager/tests/common/mod.rs
+++ b/src/crates/manager/tests/common/mod.rs
@@ -118,20 +118,22 @@ impl Manager {
         });
         for (key, value) in extra.as_object().unwrap() {
             config[key] = value.clone();
         }
         fs::write(app.join("config/application.json"), config.to_string()).unwrap();
         // 搴旂敤甯︾潃鎺ㄧ悊绋嬪簭锛岃瀹氶噷鎵嶆湁鍐呯疆妯″瀷锛涜繖閲屽彧瑕佹枃浠跺湪锛屼笉浼氱湡鐨勫惎鍔ㄥ畠
         fs::create_dir_all(app.join("builtin-model")).unwrap();
         let server = format!("llama-server{}", std::env::consts::EXE_SUFFIX);
         fs::write(app.join("builtin-model").join(server), "").unwrap();
         fs::write(web.join("index.html"), "<!doctype html>town").unwrap();
+        fs::write(web.join("game.html"), "<!doctype html>game").unwrap();
+        fs::write(web.join("login.html"), "<!doctype html>login").unwrap();
         fs::write(web.join("assets/app.js"), "void 0").unwrap();
         let ready = dir.join("ready.json");
         // 澶嶇敤鐩綍鐨勯噸鍚祴璇曪細鍏堝垹鎺変笂涓€涓繘绋嬬暀涓嬬殑灏辩华鏂囦欢锛屽埆鎶婃棫绔彛褰撴垚鏂扮殑
         let _ = fs::remove_file(&ready);
         let host = host.map_or_else(|| dir.join("no-host"), Path::to_path_buf);
         let child = Command::new(env!("CARGO_BIN_EXE_town-manager"))
             .arg("--root")
             .arg(dir.join("home"))
             .arg("--app")
             .arg(&app)
diff --git a/src/crates/manager/tests/http.rs b/src/crates/manager/tests/http.rs
index 0457a33e..6f73f04e 100644
--- a/src/crates/manager/tests/http.rs
+++ b/src/crates/manager/tests/http.rs
@@ -44,35 +44,56 @@ fn town_api_needs_session_and_static_files_stay_in_web_dir() {
     for (id, _) in manager::storage::BUILTIN_TOWNS {
         assert!(response.contains(id), "{response}");
     }
 
     // 鍐欐搷浣滆繕瑕佸簲鐢ㄨ嚜宸辩殑璇锋眰澶达細鍒殑缃戦〉甯︿笉涓婏紝灏卞彂涓嶅嚭璺ㄧ珯璇锋眰
     let post = format!(
         "POST /api/towns/default-town/close HTTP/1.1\r\nHost: 127.0.0.1\r\n{cookie}Content-Type: text/plain\r\n"
     );
     assert_eq!(manager.request(&post, "{}").0, 403);
 
-    // 闈欐€佹枃浠跺彧璁ゅ墠绔洰褰曢噷鐨勬枃浠跺悕
-    assert_eq!(manager.get("/", "").0, 200);
+    // 鏈櫥褰曟椂棣栭〉閲嶅畾鍚戝埌鐧诲綍椤?+    assert_eq!(manager.get("/", "").0, 302);
+    // 鐧诲綍椤点€侀潤鎬佹枃浠跺叕寮€
+    assert_eq!(manager.get("/login.html", "").0, 200);
     assert_eq!(manager.get("/assets/app.js", "").0, 200);
     for path in [
         "/assets/../app/config/application.json",
         "/assets/..%2Fapp%2Fconfig%2Fapplication.json",
         "/assets/%2e%2e%2fhome%2fconfig%2fcredentials.json",
         "/home/config/credentials.json",
         "/config/application.json",
     ] {
         assert_eq!(manager.get(path, "").0, 404, "{path}");
     }
 }
 
-/// 甯︿細璇?Cookie 鍜屽簲鐢ㄨ姹傚ご鐨?POST锛岃繑鍥炵姸鎬佺爜鍜屽搷搴斾綋
+/// JSON 鎺ュ彛璇锋眰锛堟棤浼氳瘽 Cookie锛夛紝杩斿洖鐘舵€佺爜涓庡搷搴斾綋锛沜ookie 鏄櫥褰曟嬁鍒扮殑 town_user 浠ょ墝
+fn call(
+    manager: &Manager,
+    method: &str,
+    path: &str,
+    body: &serde_json::Value,
+    cookie: Option<&str>,
+) -> (u16, serde_json::Value) {
+    let head = format!(
+        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Town-Client: 1\r\n\
+         Content-Type: application/json\r\n{}",
+        cookie
+            .map(|c| format!("Cookie: town_user={c}\r\n"))
+            .unwrap_or_default()
+    );
+    let (status, response) = manager.request(&head, &body.to_string());
+    (status, body_of(&response))
+}
+
+/// 甯︾敤鎴?Cookie銆佸簲鐢ㄤ細璇濆拰搴旂敤璇锋眰澶寸殑浠绘剰璇锋眰锛岃繑鍥炵姸鎬佺爜涓庡搷搴斾綋
 fn post(manager: &Manager, path: &str, body: &serde_json::Value) -> (u16, serde_json::Value) {
     let text = body.to_string();
     let (status, response) = manager.request(
         &format!(
             "POST /api/towns{path} HTTP/1.1\r\nHost: 127.0.0.1\r\nCookie: town_session={SECRET}\r\n\
              X-Town-Client: 1\r\nContent-Type: application/json\r\n"
         ),
         &text,
     );
     let json = response
@@ -689,10 +710,292 @@ fn builtin_model_resumes_after_network_break_and_never_installs_a_bad_file() {
         &admin,
     );
     let failed = builtin_until(&manager, &admin, |s| s["download"]["state"] == "error-file");
     assert_eq!(failed["installed"]["date"], "2026-10-08", "{failed}");
     assert_eq!(fs::read(&model).unwrap(), first);
     assert!(!manager
         .dir
         .join("home/builtin-model/model.gguf.part")
         .exists());
 }
+
+// ---------- T4.6 鐧诲綍椤典笌澶辫触閿佸畾 ----------
+
+/// T4.6: 鏈櫥褰曡闂椤点€佹父鎴忛〉閲嶅畾鍚戝埌鐧诲綍椤碉紱宸茬櫥褰曡闂櫥褰曢〉鍥炲埌棣栭〉锛涢潤鎬佽祫婧愬叕寮€
+#[test]
+fn html_redirect_when_not_logged_in() {
+    let manager = admin_manager("html-redirect");
+
+    // 鏈櫥褰曪細棣栭〉鍜屾父鎴忛〉閲嶅畾鍚戝埌鐧诲綍椤碉紝甯︾潃鍘熻矾寰?+    for path in ["/", "/index.html", "/game.html"] {
+        let (status, response) = manager.get(path, "");
+        assert_eq!(status, 302, "{path}: {response}");
+        let location = response
+            .lines()
+            .find_map(|line| line.strip_prefix("Location: "))
+            .unwrap_or_default();
+        let encoded = path.trim_start_matches('/');
+        let expected = if encoded.is_empty() {
+            "/login.html"
+        } else {
+            &format!("/login.html?next=%2F{encoded}")
+        };
+        assert_eq!(
+            location, expected,
+            "{path}: location mismatch in {response}"
+        );
+    }
+
+    // 鏈櫥褰曪細鐧诲綍椤靛拰闈欐€佽祫婧愬叕寮€
+    assert_eq!(manager.get("/login.html", "").0, 200);
+    assert_eq!(manager.get("/assets/app.js", "").0, 200);
+
+    // 鐧诲綍鍚庨椤垫甯歌繑鍥?+    let user = admin_login(&manager);
+    let cookie = format!("Cookie: town_user={user}\r\n");
+    assert_eq!(manager.get("/", &cookie).0, 200);
+    assert_eq!(manager.get("/index.html", &cookie).0, 200);
+    assert_eq!(manager.get("/game.html", &cookie).0, 200);
+
+    // 宸茬櫥褰曡闂櫥褰曢〉閲嶅畾鍚戝埌棣栭〉
+    let (status, response) = manager.get("/login.html", &cookie);
+    assert_eq!(status, 302, "{response}");
+    let location = response
+        .lines()
+        .find_map(|line| line.strip_prefix("Location: "))
+        .unwrap_or_default();
+    assert_eq!(location, "/");
+}
+
+/// T4.6: 鍚屼竴 IP 杩炵画澶辫触 5 娆″悗閿佸畾 99 澶╋紱鎴愬姛鐧诲綍娓呴浂锛涚鐞嗗憳鍙煡鐪嬩笌瑙ｉ攣
+#[test]
+fn ip_lock_after_5_login_failures() {
+    let trust: [(&str, &str); 3] = [
+        ("TOWN_ADMIN_USER", ADMIN),
+        ("TOWN_ADMIN_PASSWORD", ADMIN_PASS),
+        ("TOWN_TRUSTED_PROXY", "1"),
+    ];
+    let manager = Manager::start_env("ip-lock", serde_json::json!({}), &trust);
+    let admin = admin_login(&manager);
+
+    // 杈呭姪锛氬甫 X-Real-IP 澶村彂鐧诲綍璇锋眰
+    let login_ip = |ip: &str, password: &str| -> (u16, serde_json::Value) {
+        let body = serde_json::json!({ "nickname": ADMIN, "password": password }).to_string();
+        let head = format!(
+            "POST /api/auth/login HTTP/1.1\r\nHost: 127.0.0.1\r\n\
+             X-Town-Client: 1\r\nContent-Type: application/json\r\n\
+             X-Real-IP: {ip}\r\n"
+        );
+        let response = manager.request(&head, &body).1;
+        let status: u16 = response[9..12].parse().unwrap();
+        let body = body_of(&response);
+        (status, body)
+    };
+
+    // 鍓?4 娆￠敊璇彛浠わ細401锛屾彁绀轰竴鑷?+    for i in 1..=4 {
+        let (status, body) = login_ip("10.0.0.1", "wrong");
+        assert_eq!(status, 401, "绗?{i} 娆″け璐? {body}");
+        assert_eq!(body["error"], "鏄电О鎴栧彛浠ら敊璇?, "绗?{i} 娆? {body}");
+    }
+
+    // 绗?5 娆″け璐ュ悗閿佸畾
+    let (status, body) = login_ip("10.0.0.1", "wrong");
+    assert_eq!(status, 429, "绗?5 娆″簲閿佸畾: {body}");
+    assert!(
+        body["error"].as_str().is_some_and(|e| e.contains("閿佸畾")),
+        "{body}"
+    );
+
+    // 閿佸畾鏈熼棿姝ｇ‘鍙ｄ护涔熻繑鍥?429
+    let (status, body) = login_ip("10.0.0.1", ADMIN_PASS);
+    assert_eq!(status, 429, "閿佸畾鍚庢纭彛浠や篃搴旇鎷? {body}");
+
+    // 绠＄悊鍛樻煡鐪嬮攣瀹氬垪琛?+    let (status, list) = call(
+        &manager,
+        "GET",
+        "/api/admin/locks",
+        &serde_json::json!({}),
+        Some(&admin),
+    );
+    assert_eq!(status, 200, "{list}");
+    let locks = list["locks"].as_array().unwrap();
+    assert!(!locks.is_empty(), "搴旀湁閿佸畾璁板綍");
+    let lock = &locks[0];
+    assert_eq!(lock["ip"], "10.0.0.1");
+    assert_eq!(lock["failures"], 5);
+    assert!(lock["locked_until"].as_u64().is_some_and(|t| t > 0));
+
+    // 鏅€氱帺瀹朵笉鑳芥煡鐪嬮攣瀹氬垪琛?+    let code = new_code(&manager, &admin);
+    let player = register_player(&manager, &code, "xiaomei_lock", "player-pass-1");
+    let (status, body) = call(
+        &manager,
+        "GET",
+        "/api/admin/locks",
+        &serde_json::json!({}),
+        Some(&player),
+    );
+    assert_eq!(status, 403, "{body}");
+
+    // 绠＄悊鍛樿В閿?+    let (status, body) = call(
+        &manager,
+        "POST",
+        "/api/admin/locks/unlock",
+        &serde_json::json!({ "ip": "10.0.0.1" }),
+        Some(&admin),
+    );
+    assert_eq!(status, 200, "{body}");
+    assert_eq!(body["ok"], true);
+
+    // 瑙ｉ攣鍚庢纭彛浠ゅ彲浠ョ櫥褰?+    let (status, body) = login_ip("10.0.0.1", ADMIN_PASS);
+    assert_eq!(status, 200, "瑙ｉ攣鍚庡簲鑳界櫥褰? {body}");
+
+    // 绌洪攣瀹氬垪琛?+    let (status, list) = call(
+        &manager,
+        "GET",
+        "/api/admin/locks",
+        &serde_json::json!({}),
+        Some(&admin),
+    );
+    assert_eq!(status, 200);
+    let locks = list["locks"].as_array().unwrap();
+    assert!(locks.is_empty(), "瑙ｉ攣鍚庡垪琛ㄥ簲涓虹┖");
+}
+
+/// T4.6: 鎴愬姛鐧诲綍娓呴浂涔嬪墠澶辫触娆℃暟锛堝け璐?鎴愬姛+澶辫触涓嶇疮璁★級
+#[test]
+fn successful_login_resets_failure_count() {
+    let trust: [(&str, &str); 3] = [
+        ("TOWN_ADMIN_USER", ADMIN),
+        ("TOWN_ADMIN_PASSWORD", ADMIN_PASS),
+        ("TOWN_TRUSTED_PROXY", "1"),
+    ];
+    let manager = Manager::start_env("ip-reset", serde_json::json!({}), &trust);
+    let _admin = admin_login(&manager);
+
+    let login_ip = |ip: &str, password: &str| -> (u16, serde_json::Value) {
+        let body = serde_json::json!({ "nickname": ADMIN, "password": password }).to_string();
+        let head = format!(
+            "POST /api/auth/login HTTP/1.1\r\nHost: 127.0.0.1\r\n\
+             X-Town-Client: 1\r\nContent-Type: application/json\r\n\
+             X-Real-IP: {ip}\r\n"
+        );
+        let response = manager.request(&head, &body).1;
+        let status: u16 = response[9..12].parse().unwrap();
+        (status, body_of(&response))
+    };
+
+    // 鍏堝け璐?2 娆?+    for _ in 0..2 {
+        let (status, _) = login_ip("10.0.0.2", "wrong");
+        assert_eq!(status, 401);
+    }
+
+    // 鎴愬姛鐧诲綍娓呴浂
+    let (status, _) = login_ip("10.0.0.2", ADMIN_PASS);
+    assert_eq!(status, 200);
+
+    // 鍐嶉敊 4 娆′粛涓嶉攣锛堣鏁颁粠 0 閲嶆柊寮€濮嬶級
+    for i in 1..=4 {
+        let (status, body) = login_ip("10.0.0.2", "wrong");
+        assert_eq!(status, 401, "娓呴浂鍚庣 {i} 娆″け璐? {body}");
+    }
+
+    // 绗?5 娆★紙浠庢竻闆跺悗绠楋級鎵嶉攣
+    let (status, _) = login_ip("10.0.0.2", "wrong");
+    assert_eq!(status, 429, "娓呴浂鍚庣疮璁?5 娆″簲閿佸畾");
+}
+
+/// T4.6: 閿佸畾鐘舵€佹寔涔呭寲鍒?login-locks.json锛岄噸鍚悗浠嶇敓鏁?+#[test]
+fn lock_persists_across_restart() {
+    let dir =
+        std::env::temp_dir().join(format!("town-manager-lock-persist-{}", std::process::id()));
+    let _ = fs::remove_dir_all(&dir);
+    let trust: [(&str, &str); 3] = [
+        ("TOWN_ADMIN_USER", ADMIN),
+        ("TOWN_ADMIN_PASSWORD", ADMIN_PASS),
+        ("TOWN_TRUSTED_PROXY", "1"),
+    ];
+    let first = Manager::start_at(
+        "lock-persist",
+        Path::new(&dir),
+        serde_json::json!({}),
+        &trust,
+    );
+
+    let login_ip = |mgr: &Manager, ip: &str, password: &str| -> (u16, serde_json::Value) {
+        let body = serde_json::json!({ "nickname": ADMIN, "password": password }).to_string();
+        let head = format!(
+            "POST /api/auth/login HTTP/1.1\r\nHost: 127.0.0.1\r\n\
+             X-Town-Client: 1\r\nContent-Type: application/json\r\n\
+             X-Real-IP: {ip}\r\n"
+        );
+        let response = mgr.request(&head, &body).1;
+        let status: u16 = response[9..12].parse().unwrap();
+        (status, body_of(&response))
+    };
+
+    // 閿佸畾涓€涓?IP
+    for _ in 0..5 {
+        login_ip(&first, "192.168.1.100", "wrong");
+    }
+    let (status, _) = login_ip(&first, "192.168.1.100", ADMIN_PASS);
+    assert_eq!(status, 429, "搴旇閿佸畾");
+
+    // 纭鏂囦欢瀛樺湪
+    let lock_file = dir.join("home/login-locks.json");
+    assert!(lock_file.exists(), "閿佸畾鏂囦欢搴斿瓨鍦?);
+
+    drop(first);
+
+    // 閲嶅惎锛氶攣瀹氫粛鏈夋晥
+    let second = Manager::start_at(
+        "lock-persist",
+        Path::new(&dir),
+        serde_json::json!({}),
+        &trust,
+    );
+    let (status, _) = login_ip(&second, "192.168.1.100", ADMIN_PASS);
+    assert_eq!(status, 429, "閲嶅惎鍚庨攣瀹氬簲浠嶆湁鏁?);
+
+    drop(second);
+    let _ = fs::remove_dir_all(&dir);
+}
+
+/// T4.6: 鏈缃?TOWN_TRUSTED_PROXY 鏃朵笉淇′换 X-Real-IP锛屾寜 TCP 瀵圭鍦板潃璁板綍
+#[test]
+fn ignores_x_real_ip_without_trusted_proxy() {
+    let manager = admin_manager("no-proxy");
+    let _admin = admin_login(&manager);
+
+    // 鍙戝甫 X-Real-IP 鐨勭櫥褰曡姹傦細娌℃湁 TOWN_TRUSTED_PROXY 鏃跺簲蹇界暐璇ュご
+    // 鎵€鏈夊け璐ラ兘璁板湪 127.0.0.1 涓婏紙TCP 瀵圭锛?+    let login_ip = |ip: &str, password: &str| -> (u16, serde_json::Value) {
+        let body = serde_json::json!({ "nickname": ADMIN, "password": password }).to_string();
+        let head = format!(
+            "POST /api/auth/login HTTP/1.1\r\nHost: 127.0.0.1\r\n\
+             X-Town-Client: 1\r\nContent-Type: application/json\r\n\
+             X-Real-IP: {ip}\r\n"
+        );
+        let response = manager.request(&head, &body).1;
+        let status: u16 = response[9..12].parse().unwrap();
+        (status, body_of(&response))
+    };
+
+    // 鐢ㄤ笉鍚岀殑 X-Real-IP 澶辫触 5 娆★細鍥犱负娌℃湁淇′换浠ｇ悊锛岄兘璁板湪 127.0.0.1 涓?+    // 绗?5 娆′細閿佸畾 127.0.0.1
+    for i in 1..=5 {
+        let ip = format!("10.0.0.{}", i);
+        let (status, _) = login_ip(&ip, "wrong");
+        if i < 5 {
+            assert_eq!(status, 401, "绗?{i} 娆?);
+        } else {
+            assert_eq!(status, 429, "绗?5 娆″簲閿佸畾 127.0.0.1");
+        }
+    }
+}
diff --git a/src/frontend/town-2d/login.html b/src/frontend/town-2d/login.html
new file mode 100644
index 00000000..44719a1b
--- /dev/null
+++ b/src/frontend/town-2d/login.html
@@ -0,0 +1,11 @@
+<!doctype html>
+<html lang="zh-CN">
+  <head>
+    <meta charset="utf-8" />
+    <meta name="viewport" content="width=device-width, initial-scale=1" />
+    <title>鐧诲綍 - AI灏忛晣</title>
+  </head>
+  <body>
+    <script type="module" src="/src/loginEntry.ts"></script>
+  </body>
+</html>
\ No newline at end of file
diff --git a/src/frontend/town-2d/src/launcher/admin.ts b/src/frontend/town-2d/src/launcher/admin.ts
index 01f59d2f..c29126ad 100644
--- a/src/frontend/town-2d/src/launcher/admin.ts
+++ b/src/frontend/town-2d/src/launcher/admin.ts
@@ -30,62 +30,72 @@ interface CodeEntry {
 interface TownEntry {
   id: string
   name: string
 }
 
 interface MemberList {
   owner: string | null
   members: { user: string; joined_at: number }[]
 }
 
+interface LockEntry {
+  ip: string
+  failures: number
+  locked_until: number
+}
+
 export function createAdminConsole() {
   const dialog = el('dialog', '', 'admin-console')
   dialog.setAttribute('aria-labelledby', 'admin-console-title')
   const head = el('header', '', 'admin-head')
   const title = el('h1', '绠＄悊鍚庡彴')
   title.id = 'admin-console-title'
   const close = button('鍏抽棴', () => dialog.close(), 'admin-close')
   head.append(title, close)
   const body = el('div', '', 'admin-body')
   const status = el('p', '', 'admin-status')
   status.setAttribute('role', 'status')
   const usersSection = el('section', '', 'admin-section')
   const codesSection = el('section', '', 'admin-section')
   const worldsSection = el('section', '', 'admin-section')
   const librarySection = el('section', '', 'admin-section')
-  body.append(usersSection, codesSection, worldsSection, librarySection, status)
+  const locksSection = el('section', '', 'admin-section')
+  body.append(usersSection, codesSection, worldsSection, librarySection, locksSection, status)
   dialog.append(head, body)
   document.body.append(dialog)
 
   let me = ''
   let users: UserEntry[] = []
   let codes: CodeEntry[] = []
   let towns: TownEntry[] = []
   let templates: ResidentTemplate[] = []
   let details = new Map<string, MemberList | null>()
+  let locks: LockEntry[] = []
 
   function setStatus(text: string, bad = false) {
     status.textContent = text
     status.classList.toggle('is-bad', bad)
   }
 
   async function load() {
-    const [userList, codeList, townList, libraryList] = await Promise.all([
+    const [userList, codeList, townList, libraryList, lockList] = await Promise.all([
       request<{ users: UserEntry[] }>('/api/admin/users'),
       request<{ codes: CodeEntry[] }>('/api/admin/codes'),
       request<{ towns: TownEntry[] }>('/api/towns'),
       request<{ templates: ResidentTemplate[] }>('/api/admin/library'),
+      request<{ locks: LockEntry[] }>('/api/admin/locks'),
     ])
     users = userList.users
     codes = codeList.codes
     towns = townList.towns
     templates = libraryList.templates
+    locks = lockList.locks
     const members = await Promise.all(
       towns.map((town) =>
         request<MemberList>(`/api/towns/${encodeURIComponent(town.id)}/members`).catch(() => null)
       )
     )
     details = new Map(towns.map((town, index) => [town.id, members[index] ?? null]))
     render()
   }
 
   async function act(run: () => Promise<string>) {
@@ -102,20 +112,21 @@ export function createAdminConsole() {
   function userName(id: string | null | undefined) {
     if (!id) return '鏈寚娲?
     return users.find((user) => user.id === id)?.nickname ?? id
   }
 
   function render() {
     renderUsers()
     renderCodes()
     renderWorlds()
     renderLibrary()
+    renderLocks()
   }
 
   function renderUsers() {
     const list = el('div', '', 'admin-list')
     for (const user of users) {
       const row = el('div', '', 'admin-row')
       const who = el('div', '', 'admin-who')
       who.append(el('b', user.nickname))
       if (user.id === me) who.append(el('span', '鎴?, 'ui-chip'))
       if (user.admin) who.append(el('span', '绠＄悊鍛?, 'ui-chip ok'))
@@ -434,20 +445,61 @@ export function createAdminConsole() {
       el(
         'p',
         '鐜╁浠庤鑹插簱閫夋嫨瑙掕壊鏂板缓銆傝嚜甯﹁鑹插彧璇伙紝鑷畾涔夎鑹插彲浠ョ紪杈戯紱褰掓。鍚庣帺瀹朵笉鍐嶈兘閫夈€?,
         'admin-hint'
       ),
       button('鏂板缓瑙掕壊', () => openLibraryEditor(), 'primary'),
       list
     )
   }
 
+  function formatLockTime(timestamp: number): string {
+    if (!timestamp) return '-'
+    const date = new Date(timestamp * 1000)
+    return date.toLocaleString('zh-CN')
+  }
+
+  function renderLocks() {
+    const list = el('div', '', 'admin-list')
+    if (locks.length === 0) {
+      list.append(el('p', '褰撳墠娌℃湁閿佸畾鐨?IP銆?, 'admin-note'))
+    } else {
+      for (const lock of locks) {
+        const row = el('div', '', 'admin-row')
+        const info = el('div', '', 'admin-who')
+        info.append(
+          el('b', lock.ip),
+          el('span', `澶辫触 ${lock.failures} 娆, 'admin-note'),
+          el('span', `閿佸畾鑷?${formatLockTime(lock.locked_until)}`, 'admin-note')
+        )
+        const actions = el('div', '', 'admin-actions')
+        const unlockBtn = button('瑙ｉ攣', () => {
+          void act(async () => {
+            await request('/api/admin/locks/unlock', {
+              method: 'POST',
+              body: { ip: lock.ip },
+            })
+            return `宸茶В閿?${lock.ip}`
+          })
+        })
+        actions.append(unlockBtn)
+        row.append(info, actions)
+        list.append(row)
+      }
+    }
+    locksSection.replaceChildren(
+      el('h2', '鐧诲綍閿佸畾'),
+      el('p', '鍚屼竴 IP 杩炵画鐧诲綍澶辫触 5 娆′細琚攣瀹?99 澶┿€傜鐞嗗憳鍙湪姝ゆ煡鐪嬪苟鎵嬪姩瑙ｉ攣銆?, 'admin-hint'),
+      list
+    )
+  }
+
   return {
     open(account: Account) {
       me = account.id
       if (!dialog.open) dialog.showModal()
       setStatus('姝ｅ湪鍔犺浇鈥?)
       load().then(
         () => setStatus(''),
         (error) => setStatus(errorText(error), true)
       )
     },
diff --git a/src/frontend/town-2d/src/loginEntry.ts b/src/frontend/town-2d/src/loginEntry.ts
new file mode 100644
index 00000000..375e9831
--- /dev/null
+++ b/src/frontend/town-2d/src/loginEntry.ts
@@ -0,0 +1,121 @@
+// 鐙珛鐧诲綍椤碉細鐧诲綍/娉ㄥ唽涓や釜椤电锛岃皟鐢ㄧ幇鏈?/api/auth/login 涓?/api/auth/register
+// 鎴愬姛鍚庢寜 next 鍙傛暟鍥炲埌鍘熼〉闈紱next 鍙帴鍙椾互 / 寮€澶翠笖涓嶄互 // 寮€澶寸殑绔欏唴鍦板潃
+import { el } from 'town-shared/dom'
+import { errorText } from 'town-shared/format'
+import './launcher/account.css'
+
+/** 鏍￠獙 next 鍙傛暟锛氬彧鎺ュ彈浠?/ 寮€澶翠笖涓嶄互 // 寮€澶寸殑绔欏唴璺緞 */
+export function safeNext(raw: string): string {
+  if (raw.startsWith('/') && !raw.startsWith('//')) return raw
+  return '/'
+}
+
+async function signIn(nickname: string, password: string): Promise<void> {
+  const response = await fetch('/api/auth/login', {
+    method: 'POST',
+    headers: { 'Content-Type': 'application/json', 'X-Town-Client': '1' },
+    body: JSON.stringify({ nickname, password }),
+  })
+  if (!response.ok) {
+    const body = await response.json().catch(() => ({}))
+    throw new Error(body.error ?? `HTTP ${response.status}`)
+  }
+}
+
+async function signUp(code: string, nickname: string, password: string): Promise<void> {
+  const response = await fetch('/api/auth/register', {
+    method: 'POST',
+    headers: { 'Content-Type': 'application/json', 'X-Town-Client': '1' },
+    body: JSON.stringify({ code, nickname, password }),
+  })
+  if (!response.ok) {
+    const body = await response.json().catch(() => ({}))
+    throw new Error(body.error ?? `HTTP ${response.status}`)
+  }
+}
+
+function main() {
+  const next = safeNext(new URLSearchParams(location.search).get('next') ?? '')
+  const layer = el('div', '', 'login-layer')
+  const card = el('form', '', 'login-card')
+  const brand = el('h1', 'AI 灏忛晣')
+  const intro = el('p', '鐧诲綍鍚庡彲浠ョ湅鍒颁綘鍔犲叆鐨勫皬闀囥€?, 'login-intro')
+  const tabs = el('div', '', 'login-tabs')
+  const loginTab = el('button', '鐧诲綍', 'login-tab')
+  const registerTab = el('button', '娉ㄥ唽', 'login-tab')
+  tabs.append(loginTab, registerTab)
+
+  const nicknameField = el('label', '', 'login-field')
+  nicknameField.append(el('span', '鏄电О'))
+  const nickname = el('input')
+  nickname.required = true
+  nickname.minLength = 2
+  nickname.maxLength = 16
+  nickname.autocomplete = 'username'
+  nicknameField.append(nickname)
+
+  const codeField = el('label', '', 'login-field')
+  codeField.append(el('span', '娉ㄥ唽鐮?))
+  const code = el('input')
+  code.required = true
+  code.autocomplete = 'one-time-code'
+  codeField.append(code)
+
+  const passwordField = el('label', '', 'login-field')
+  passwordField.append(el('span', '鍙ｄ护'))
+  const password = el('input')
+  password.type = 'password'
+  password.required = true
+  password.minLength = 8
+  password.maxLength = 64
+  password.autocomplete = 'current-password'
+  passwordField.append(password)
+
+  const error = el('p', '', 'login-error')
+  error.setAttribute('role', 'alert')
+  const submit = el('button', '鐧诲綍', 'login-submit')
+  submit.type = 'submit'
+  const note = el('p', '娌℃湁璐﹀彿锛熷悜绠＄悊鍛樿涓€涓敞鍐岀爜銆?, 'login-note')
+  card.append(brand, intro, tabs, nicknameField, codeField, passwordField, error, submit, note)
+  layer.append(card)
+  document.body.append(layer)
+
+  let mode: 'login' | 'register' = 'login'
+  function setMode(next: 'login' | 'register') {
+    mode = next
+    codeField.hidden = next === 'login'
+    code.required = next === 'register'
+    submit.textContent = next === 'login' ? '鐧诲綍' : '娉ㄥ唽骞剁櫥褰?
+    password.autocomplete = next === 'login' ? 'current-password' : 'new-password'
+    loginTab.setAttribute('aria-pressed', String(next === 'login'))
+    registerTab.setAttribute('aria-pressed', String(next === 'register'))
+    error.textContent = ''
+  }
+  setMode('login')
+  loginTab.onclick = () => setMode('login')
+  registerTab.onclick = () => setMode('register')
+
+  card.onsubmit = (event) => {
+    event.preventDefault()
+    if (submit.disabled) return
+    submit.disabled = true
+    error.textContent = ''
+    const action =
+      mode === 'login'
+        ? signIn(nickname.value.trim(), password.value)
+        : signUp(code.value.trim(), nickname.value.trim(), password.value)
+    action
+      .then(() => {
+        location.href = next
+      })
+      .catch((failure) => {
+        error.textContent = errorText(failure)
+        password.focus()
+      })
+      .finally(() => (submit.disabled = false))
+  }
+
+  nickname.focus()
+}
+
+if (typeof document !== 'undefined') main()
\ No newline at end of file
diff --git a/src/frontend/town-2d/vite.config.ts b/src/frontend/town-2d/vite.config.ts
index 8f1105f6..96b54eb9 100644
--- a/src/frontend/town-2d/vite.config.ts
+++ b/src/frontend/town-2d/vite.config.ts
@@ -19,14 +19,14 @@ export default defineConfig({
           fileURLToPath(new URL('../../', import.meta.url)),
           fileURLToPath(new URL('./dist', import.meta.url))
         )
       },
     },
   ],
   server: { port: 5174, host: '127.0.0.1', strictPort: true, proxy },
   preview: { port: 5174, host: '127.0.0.1', strictPort: true, proxy },
   build: {
     rollupOptions: {
-      input: { index: 'index.html', game: 'game.html' },
+      input: { index: 'index.html', game: 'game.html', login: 'login.html' },
     },
   },
 })
diff --git a/src/frontend/town-shared/tests/login-lock.test.mjs b/src/frontend/town-shared/tests/login-lock.test.mjs
new file mode 100644
index 00000000..bbb5353b
--- /dev/null
+++ b/src/frontend/town-shared/tests/login-lock.test.mjs
@@ -0,0 +1,25 @@
+// T4.6 鍓嶇绾€昏緫娴嬭瘯锛氱櫥褰曢〉 next 鍙傛暟鏍￠獙
+import test from 'node:test'
+import assert from 'node:assert/strict'
+import { safeNext } from '../../town-2d/src/loginEntry.ts'
+
+test('safeNext 鍙帴鍙椾互鍗曚釜 / 寮€澶淬€佷笉鍖呭惈 // 鐨勭珯鍐呰矾寰?, () => {
+  // 姝ｅ父绔欏唴璺緞
+  assert.equal(safeNext('/'), '/')
+  assert.equal(safeNext('/game.html'), '/game.html')
+  assert.equal(safeNext('/index.html'), '/index.html')
+  assert.equal(safeNext('/api/towns'), '/api/towns')
+
+  // 鍙屾枩绾垮崗璁吉瑁?+  assert.equal(safeNext('//evil.com'), '/')
+  assert.equal(safeNext('//evil.com/path'), '/')
+
+  // 澶栭摼
+  assert.equal(safeNext('http://evil.com'), '/')
+  assert.equal(safeNext('https://evil.com'), '/')
+
+  // 绌哄瓧绗︿覆鍜岀浉瀵硅矾寰?+  assert.equal(safeNext(''), '/')
+  assert.equal(safeNext('evil'), '/')
+  assert.equal(safeNext('../config'), '/')
+})
\ No newline at end of file
