## commits
8003ce22 T4.6 淇: 鐧诲綍椤垫祴璇曟敼鐢ㄧ函閫昏緫妯″潡锛屽綍鍍忔瘮瀵规寜鏃佽杩囨护璋冩暣锛岄攣瀹氭枃浠舵崯鍧忔椂鎷掔粷鍚姩

## stat
 src/crates/manager/src/auth.rs                     | 10 ++-------
 src/crates/manager/src/lib.rs                      |  2 +-
 src/crates/manager/src/login_guard.rs              | 24 +++++++++++++++++++---
 src/frontend/town-2d/src/loginEntry.ts             |  7 +------
 src/frontend/town-2d/src/loginNext.ts              |  5 +++++
 src/frontend/town-shared/tests/login-lock.test.mjs |  2 +-
 src/scripts/tests/replay-reel.test.mjs             | 20 ++++++++++++++++--
 7 files changed, 49 insertions(+), 21 deletions(-)

## diff
diff --git a/src/crates/manager/src/auth.rs b/src/crates/manager/src/auth.rs
index 6d1d6d99..78a37f82 100644
--- a/src/crates/manager/src/auth.rs
+++ b/src/crates/manager/src/auth.rs
@@ -223,27 +223,21 @@ impl Auth {
                     admin.disabled = false;
                 }
                 None => users.push(User::create(&user, &password, true)?),
             }
             Ok(((), true))
         })
     }
 
     /// 鐧诲綍鎴愬姛杩斿洖鐢ㄦ埛涓庝細璇?token锛涙樀绉版垨鍙ｄ护閿欍€佽处鍙疯绂佺敤閮界粰鍚屼竴鍙ユ彁绀恒€?     /// 璐﹀彿涓嶅瓨鍦ㄤ篃璧颁竴閬嶅搱甯岋紝鍝嶅簲鏃堕棿涓嶆硠闇茶处鍙锋槸鍚﹀瓨鍦ㄣ€?-    /// ip 鐢ㄤ簬鐧诲綍澶辫触閿佸畾妫€鏌ヤ笌璁板綍銆?-    pub fn login(
-        &self,
-        _ip: &str,
-        nickname: &str,
-        password: &str,
-    ) -> Result<(User, String), ApiError> {
+    pub fn login(&self, nickname: &str, password: &str) -> Result<(User, String), ApiError> {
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
@@ -251,21 +245,21 @@ impl Auth {
 
     /// 鐧诲綍锛屽甫 IP 閿佸畾妫€鏌ャ€傚厛鏌ラ攣锛屽啀楠屽彛浠わ紝鏈€鍚庤褰曟垚鍔熸垨澶辫触
     pub fn login_with_lock(
         app: &App,
         ip: &str,
         nickname: &str,
         password: &str,
     ) -> Result<(User, String), ApiError> {
         // 鍏堟煡閿佸畾锛氳嫢宸查攣瀹氱洿鎺ヨ繑鍥?429锛屼笉鎵ц鍝堝笇
         app.login_guard.check(ip)?;
-        match app.auth.login(ip, nickname, password) {
+        match app.auth.login(nickname, password) {
             Ok((user, token)) => {
                 app.login_guard.record_success(ip)?;
                 Ok((user, token))
             }
             Err(e) => {
                 if e.status == 401 {
                     app.login_guard.record_failure(ip)?;
                     // 鍐嶆煡涓€娆★細鍒氭墠鐨勫け璐ユ伆濂借Е鍙戦攣瀹?                     app.login_guard.check(ip)?;
                 }
diff --git a/src/crates/manager/src/lib.rs b/src/crates/manager/src/lib.rs
index 536e1b52..b5d7f985 100644
--- a/src/crates/manager/src/lib.rs
+++ b/src/crates/manager/src/lib.rs
@@ -318,21 +318,21 @@ fn serve(options: Options, storage: Storage) -> Result<(), String> {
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
-    let login_guard = login_guard::LoginGuard::new(options.root.clone());
+    let login_guard = login_guard::LoginGuard::new(options.root.clone()).map_err(|e| e.message)?;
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
diff --git a/src/crates/manager/src/login_guard.rs b/src/crates/manager/src/login_guard.rs
index 4b6b8149..bb9d1944 100644
--- a/src/crates/manager/src/login_guard.rs
+++ b/src/crates/manager/src/login_guard.rs
@@ -30,27 +30,27 @@ struct LockRecord {
 struct LockFile {
     locks: HashMap<String, LockRecord>,
 }
 
 pub struct LoginGuard {
     root: PathBuf,
     records: Mutex<HashMap<String, LockRecord>>,
 }
 
 impl LoginGuard {
-    pub fn new(root: PathBuf) -> Self {
+    pub fn new(root: PathBuf) -> Result<Self, ApiError> {
         let guard = Self {
             root,
             records: Mutex::new(HashMap::new()),
         };
-        let _ = guard.load();
-        guard
+        guard.load()?;
+        Ok(guard)
     }
 
     /// 褰掍竴鍖?IP锛欼Pv4 鏄犲皠鐨?IPv6 鎸?IPv4 璁板綍
     fn normalize(ip: &str) -> String {
         match ip.parse::<IpAddr>() {
             Ok(IpAddr::V6(v6)) => {
                 if let Some(v4) = v6.to_ipv4_mapped() {
                     return v4.to_string();
                 }
                 ip.to_string()
@@ -153,10 +153,28 @@ impl LoginGuard {
 
     /// 绠＄悊鍛樿В閿佹寚瀹?IP
     pub fn unlock(&self, ip: &str) -> Result<(), ApiError> {
         let ip = Self::normalize(ip);
         let mut records = self.records.lock().unwrap();
         records.remove(&ip);
         drop(records);
         self.save()
     }
 }
+
+#[cfg(test)]
+mod tests {
+    use super::*;
+
+    #[test]
+    fn a_corrupt_lock_file_blocks_startup_instead_of_clearing_locks() {
+        let dir = std::env::temp_dir().join(format!(
+            "town-login-lock-corrupt-{}-{}",
+            std::process::id(),
+            unix_now()
+        ));
+        std::fs::create_dir_all(&dir).unwrap();
+        std::fs::write(dir.join("login-locks.json"), "{not json").unwrap();
+        assert!(LoginGuard::new(dir.clone()).is_err());
+        let _ = std::fs::remove_dir_all(dir);
+    }
+}
diff --git a/src/frontend/town-2d/src/loginEntry.ts b/src/frontend/town-2d/src/loginEntry.ts
index 375e9831..f2dc6a3b 100644
--- a/src/frontend/town-2d/src/loginEntry.ts
+++ b/src/frontend/town-2d/src/loginEntry.ts
@@ -1,22 +1,17 @@
 // 鐙珛鐧诲綍椤碉細鐧诲綍/娉ㄥ唽涓や釜椤电锛岃皟鐢ㄧ幇鏈?/api/auth/login 涓?/api/auth/register
 // 鎴愬姛鍚庢寜 next 鍙傛暟鍥炲埌鍘熼〉闈紱next 鍙帴鍙椾互 / 寮€澶翠笖涓嶄互 // 寮€澶寸殑绔欏唴鍦板潃
 import { el } from 'town-shared/dom'
 import { errorText } from 'town-shared/format'
+import { safeNext } from './loginNext'
 import './launcher/account.css'
 
-/** 鏍￠獙 next 鍙傛暟锛氬彧鎺ュ彈浠?/ 寮€澶翠笖涓嶄互 // 寮€澶寸殑绔欏唴璺緞 */
-export function safeNext(raw: string): string {
-  if (raw.startsWith('/') && !raw.startsWith('//')) return raw
-  return '/'
-}
-
 async function signIn(nickname: string, password: string): Promise<void> {
   const response = await fetch('/api/auth/login', {
     method: 'POST',
     headers: { 'Content-Type': 'application/json', 'X-Town-Client': '1' },
     body: JSON.stringify({ nickname, password }),
   })
   if (!response.ok) {
     const body = await response.json().catch(() => ({}))
     throw new Error(body.error ?? `HTTP ${response.status}`)
   }
diff --git a/src/frontend/town-2d/src/loginNext.ts b/src/frontend/town-2d/src/loginNext.ts
new file mode 100644
index 00000000..c6b5231c
--- /dev/null
+++ b/src/frontend/town-2d/src/loginNext.ts
@@ -0,0 +1,5 @@
+/** 鏍￠獙 next 鍙傛暟锛氬彧鎺ュ彈浠?/ 寮€澶翠笖涓嶄互 // 寮€澶寸殑绔欏唴璺緞 */
+export function safeNext(raw: string): string {
+  if (raw.startsWith('/') && !raw.startsWith('//')) return raw
+  return '/'
+}
\ No newline at end of file
diff --git a/src/frontend/town-shared/tests/login-lock.test.mjs b/src/frontend/town-shared/tests/login-lock.test.mjs
index bbb5353b..27e5bbe4 100644
--- a/src/frontend/town-shared/tests/login-lock.test.mjs
+++ b/src/frontend/town-shared/tests/login-lock.test.mjs
@@ -1,14 +1,14 @@
 // T4.6 鍓嶇绾€昏緫娴嬭瘯锛氱櫥褰曢〉 next 鍙傛暟鏍￠獙
 import test from 'node:test'
 import assert from 'node:assert/strict'
-import { safeNext } from '../../town-2d/src/loginEntry.ts'
+import { safeNext } from '../../town-2d/src/loginNext.ts'
 
 test('safeNext 鍙帴鍙椾互鍗曚釜 / 寮€澶淬€佷笉鍖呭惈 // 鐨勭珯鍐呰矾寰?, () => {
   // 姝ｅ父绔欏唴璺緞
   assert.equal(safeNext('/'), '/')
   assert.equal(safeNext('/game.html'), '/game.html')
   assert.equal(safeNext('/index.html'), '/index.html')
   assert.equal(safeNext('/api/towns'), '/api/towns')
 
   // 鍙屾枩绾垮崗璁吉瑁?   assert.equal(safeNext('//evil.com'), '/')
diff --git a/src/scripts/tests/replay-reel.test.mjs b/src/scripts/tests/replay-reel.test.mjs
index 1c7be7f4..1a5fd180 100644
--- a/src/scripts/tests/replay-reel.test.mjs
+++ b/src/scripts/tests/replay-reel.test.mjs
@@ -18,43 +18,59 @@ const canonical = (value) =>
   JSON.stringify(value, (_, v) =>
     v && typeof v === 'object' && !Array.isArray(v)
       ? Object.fromEntries(
           Object.keys(v)
             .sort()
             .map((k) => [k, v[k]])
         )
       : v
   )
 const distinct = (list) => list.filter((item, i) => i === 0 || item !== list[i - 1])
+/** 褰曞儚瀛樺畬鏁村悕鍐岋紙鍚?thought锛夛紝椤甸潰鏃佽鏃舵敹涓嶅埌 thought銆傛瘮瀵规椂浠庡綍鍍忓悕鍐屽幓鎺?thought銆?*/
+const stripThought = (roster) => {
+  if (!roster || !roster.locales) return roster
+  return {
+    ...roster,
+    locales: roster.locales.map((locale) => ({
+      ...locale,
+      members: (locale.members ?? []).map((m) => {
+        const { thought, ...rest } = m
+        return rest
+      }),
+    })),
+  }
+}
 
-test('褰曚笅鐨勪竴鍗疯鍥炴潵锛岄〉闈㈠綋鏃舵敹鍒扮殑鍚嶅唽鍜屼笘鐣屾棩蹇椾竴浠戒笉宸?, () => {
+test('褰曚笅鐨勪竴鍗疯鍥炴潵锛岄〉闈㈠綋鏃舵敹鍒扮殑鍚嶅唽锛堥櫎 thought 澶栵級鍜屼笘鐣屾棩蹇椾竴浠戒笉宸?, () => {
   assert.ok(
     fs.existsSync(sample),
     `缂哄皯 ${sample}锛氬厛杩愯 cargo test -p host --test host recording`
   )
   const dir = path.join(sample, 'reel')
   const header = JSON.parse(fs.readFileSync(path.join(dir, 'header.json'), 'utf8'))
   assert.equal(header.format, FORMAT)
   const recorded = []
   const state = createRosterState()
   for (const name of segmentFiles(fs.readdirSync(dir))) {
     const raw = fs.readFileSync(path.join(dir, name))
     const text = (name.endsWith('.gz') ? zlib.gunzipSync(raw) : raw).toString('utf8')
     for (const item of messages(parseSegment(text), state)) recorded.push(item.msg)
   }
   const received = fs
     .readFileSync(path.join(sample, 'received.jsonl'), 'utf8')
     .split('\n')
     .filter(Boolean)
     .map((line) => JSON.parse(line))
   const rosters = (list) => distinct(list.filter((m) => m.type === 'roster').map(canonical))
-  const reel = rosters(recorded)
+  // 褰曞儚瀛樺畬鏁村悕鍐岋紙鍚?thought锛夛紝姣斿鍓嶅幓鎺?thought 鍐嶄笌椤甸潰鏀跺埌鐨勫叕寮€鍚嶅唽姣斿
+  const rostersWithoutThought = (list) => rosters(list.map(stripThought))
+  const reel = rostersWithoutThought(recorded)
   const live = rosters(received)
   assert.ok(live.length >= 10, `椤甸潰鍙敹鍒?${live.length} 浠戒笉鍚岀殑鍚嶅唽`)
   const from = reel.indexOf(live[0])
   assert.ok(from >= 0, '褰曞儚閲屾壘涓嶅埌椤甸潰鏀跺埌鐨勭涓€浠藉悕鍐?)
   assert.deepEqual(reel.slice(from, from + live.length), live)
   const events = (list) => list.filter((m) => m.type === 'event').map(canonical)
   const recordedEvents = events(recorded)
   let at = 0
   for (const event of events(received)) {
     at = recordedEvents.indexOf(event, at)
