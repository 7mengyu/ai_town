//! 集成测试共用的夹具：真实进程、临时目录，不启动世界、不读用户数据和密钥。
//! 各测试二进制只用其中一部分方法，未用属正常。
#![allow(dead_code)]
use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

pub const SECRET: &str = "test-session-secret";

pub struct Manager {
    child: Child,
    /// 临时目录：home/ 是数据目录，app/ 是应用自带数据，web/ 是前端构建
    pub dir: PathBuf,
    /// drop 时是否删除目录（start_at 交给测试自己清理）
    cleanup: bool,
    pub port: u16,
}

impl Drop for Manager {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        if self.cleanup {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }
}

impl Manager {
    pub fn start(name: &str) -> Self {
        Self::start_env(name, serde_json::json!({}), &[])
    }

    /// extra 里的字段写进应用配置
    pub fn start_with(name: &str, extra: serde_json::Value) -> Self {
        Self::start_env(name, extra, &[])
    }

    /// env 里的键值作为环境变量传给子进程
    pub fn start_env(name: &str, extra: serde_json::Value, env: &[(&str, &str)]) -> Self {
        Self::start_env_host(name, extra, env, None)
    }

    /// 和 start_env 一样，另外带命令行开关（如 --mock-llm）
    pub fn start_env_flags(
        name: &str,
        extra: serde_json::Value,
        env: &[(&str, &str)],
        flags: &[&str],
    ) -> Self {
        Self::start_full(name, extra, env, None, flags)
    }

    /// 和 start_env 一样，另外指定世界进程；不指定时用一个不存在的路径，开镇会失败
    pub fn start_env_host(
        name: &str,
        extra: serde_json::Value,
        env: &[(&str, &str)],
        host: Option<&Path>,
    ) -> Self {
        Self::start_full(name, extra, env, host, &[])
    }

    pub fn start_full(
        name: &str,
        extra: serde_json::Value,
        env: &[(&str, &str)],
        host: Option<&Path>,
        flags: &[&str],
    ) -> Self {
        let dir = std::env::temp_dir().join(format!("town-manager-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        Self::start_at_dir(name, dir, true, extra, env, host, flags)
    }

    /// 用现成目录启动（重启类测试用），目录由调用方清理
    pub fn start_at(
        name: &str,
        dir: &Path,
        extra: serde_json::Value,
        env: &[(&str, &str)],
    ) -> Self {
        Self::start_at_dir(name, dir.to_path_buf(), false, extra, env, None, &[])
    }

    fn start_at_dir(
        name: &str,
        dir: PathBuf,
        cleanup: bool,
        extra: serde_json::Value,
        env: &[(&str, &str)],
        host: Option<&Path>,
        flags: &[&str],
    ) -> Self {
        let _ = name;
        let (app, web) = (dir.join("app"), dir.join("web"));
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        fs::create_dir_all(app.join("config")).unwrap();
        fs::create_dir_all(web.join("assets")).unwrap();
        // 应用自带的内置地图
        for (_, map) in manager::storage::BUILTIN_TOWNS {
            fs::create_dir_all(app.join(map).parent().unwrap()).unwrap();
            fs::copy(repo.join(map), app.join(map)).unwrap();
        }
        // 道具库和场景包用仓库里的（绝对路径）；模型服务和密钥只在临时目录里，读不到仓库的密钥
        let data = |p: &str| repo.join(p).canonicalize().unwrap();
        let mut config = serde_json::json!({
            "port": 0,
            "topology_path": "data/maps/2d-town/map.json",
            "providers_path": "config/providers.json",
            "credentials_path": "config/credentials.json",
            "prop_catalog_path": data("data/props/core/definitions.json"),
            "legacy_prop_catalog_path": data("data/props/compatibility/retired-core-20260925.json"),
            "scene_assets_path": data("data/scene-assets"),
        });
        for (key, value) in extra.as_object().unwrap() {
            config[key] = value.clone();
        }
        fs::write(app.join("config/application.json"), config.to_string()).unwrap();
        // 应用带着推理程序，设定里才有内置模型；这里只要文件在，不会真的启动它
        fs::create_dir_all(app.join("builtin-model")).unwrap();
        let server = format!("llama-server{}", std::env::consts::EXE_SUFFIX);
        fs::write(app.join("builtin-model").join(server), "").unwrap();
        fs::write(web.join("index.html"), "<!doctype html>town").unwrap();
        fs::write(web.join("game.html"), "<!doctype html>game").unwrap();
        fs::write(web.join("login.html"), "<!doctype html>login").unwrap();
        fs::write(web.join("assets/app.js"), "void 0").unwrap();
        let ready = dir.join("ready.json");
        // 复用目录的重启测试：先删掉上一个进程留下的就绪文件，别把旧端口当成新的
        let _ = fs::remove_file(&ready);
        let host = host.map_or_else(|| dir.join("no-host"), Path::to_path_buf);
        let child = Command::new(env!("CARGO_BIN_EXE_town-manager"))
            .arg("--root")
            .arg(dir.join("home"))
            .arg("--app")
            .arg(&app)
            .arg("--web")
            .arg(&web)
            .arg("--host-bin")
            .arg(host)
            .args(["--port", "0", "--session-secret", SECRET, "--ready-file"])
            .arg(&ready)
            .args(flags)
            .envs(env.iter().copied())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(20);
        let port = loop {
            let ready: Option<serde_json::Value> = fs::read(&ready)
                .ok()
                .and_then(|b| serde_json::from_slice(&b).ok());
            if let Some(port) = ready.and_then(|r| r["port"].as_u64()) {
                break port as u16;
            }
            assert!(Instant::now() < deadline, "管理服务没有就绪");
            std::thread::sleep(Duration::from_millis(50));
        };
        Manager {
            child,
            dir,
            cleanup,
            port,
        }
    }

    /// 发一个原始请求，返回状态码和整段响应（服务端每次都关连接）。
    pub fn request(&self, head: &str, body: &str) -> (u16, String) {
        let mut stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        let length = if body.is_empty() {
            String::new()
        } else {
            format!("Content-Length: {}\r\n", body.len())
        };
        write!(stream, "{head}{length}\r\n{body}").unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).unwrap();
        let status = response[9..12].parse().unwrap();
        (status, response)
    }

    pub fn get(&self, path: &str, extra: &str) -> (u16, String) {
        self.request(
            &format!(
                "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\n{extra}",
                self.port
            ),
            "",
        )
    }
}
