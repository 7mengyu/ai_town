//! 管理服务集成测试用的假世界进程：写就绪文件，并回答开镇时要用的世界身份与设定查询。
//! 只用于验证管理服务（尤其是不同 Host 头下返回的世界地址）；打包只构建 town-manager，不会带上它。
use serde_json::{json, Value};
use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use tungstenite::Message;

fn main() {
    let mut map_document = None;
    let mut town_id = String::new();
    let mut port = 0u16;
    let mut bind = String::from("127.0.0.1");
    let mut ready_file: Option<PathBuf> = None;
    let mut shutdown_token = String::new();
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--map-document" => map_document = it.next(),
            "--town-id" => town_id = it.next().unwrap_or_default(),
            "--port" => port = it.next().and_then(|v| v.parse().ok()).unwrap_or(0),
            "--bind" => bind = it.next().unwrap_or_else(|| "127.0.0.1".into()),
            "--ready-file" => ready_file = it.next().map(PathBuf::from),
            "--shutdown-token" => shutdown_token = it.next().unwrap_or_default(),
            "--connection-token" | "--player-token-key" | "--speed" | "--save-file"
            | "--mock-delay" | "--autosave-seconds" => {
                let _ = it.next();
            }
            _ => {}
        }
    }
    let map_hash = map_document
        .and_then(|path| fs::read(path).ok())
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .and_then(|document| document["content_hash"].as_str().map(str::to_owned))
        .unwrap_or_default();
    let identity = json!({
        "type": "world_identity",
        "town_id": town_id,
        "map_hash": map_hash,
    });
    let listener = TcpListener::bind((bind.as_str(), port)).expect("绑定世界端口失败");
    let port = listener.local_addr().expect("读取世界端口失败").port();
    let shutdown = TcpListener::bind(("127.0.0.1", 0)).expect("绑定关闭端口失败");
    let shutdown_port = shutdown.local_addr().expect("读取关闭端口失败").port();
    if let Some(path) = &ready_file {
        // 就绪文件旁边留一份启动参数：管理服务测试据此核对它传给世界进程的开关。
        if let Some(dir) = path.parent() {
            fs::write(
                dir.join("host-args.json"),
                serde_json::to_string(&argv).expect("启动参数可以序列化"),
            )
            .expect("写启动参数失败");
        }
        let ready = json!({
            "pid": std::process::id(),
            "port": port,
            "bind": bind,
            "identity": identity,
            "shutdown_port": shutdown_port,
        });
        fs::write(path, ready.to_string()).expect("写就绪文件失败");
    }
    // 管理服务退出后 stdin 关闭：跟着退出，测试不会留下孤儿进程。
    std::thread::spawn(|| {
        let mut byte = [0u8; 1];
        let _ = std::io::stdin().read(&mut byte);
        std::process::exit(0);
    });
    std::thread::spawn(move || {
        let Ok((mut stream, _)) = shutdown.accept() else {
            std::process::exit(0);
        };
        let expected = format!("town-save-and-close-v1\n{shutdown_token}");
        let mut request = vec![0u8; expected.len()];
        if stream.read_exact(&mut request).is_ok() && request == expected.as_bytes() {
            let _ = stream.write_all(b"S");
        }
        std::process::exit(0);
    });
    for stream in listener.incoming().flatten() {
        let identity = identity.clone();
        std::thread::spawn(move || serve(stream, &identity));
    }
}

fn serve(stream: std::net::TcpStream, identity: &Value) {
    let Ok(mut socket) = tungstenite::accept(stream) else {
        return;
    };
    if socket.send(Message::Text(identity.to_string())).is_err() {
        return;
    }
    loop {
        match socket.read() {
            Ok(Message::Text(text)) => {
                let request: Value = serde_json::from_str(&text).unwrap_or_default();
                if request["type"] == "get_world_settings" {
                    let settings = json!({
                        "type": "world_settings",
                        "state": { "world_id": "fake-world" },
                    });
                    if socket.send(Message::Text(settings.to_string())).is_err() {
                        return;
                    }
                }
            }
            Ok(Message::Close(_)) => return,
            Ok(_) => {}
            Err(_) => return,
        }
    }
}
