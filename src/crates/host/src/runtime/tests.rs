use crate::{
    build_runtime, load_map, network,
    runtime::Runtime,
    startup::{Args, Mode},
};
use host::{application::Application, player_token, props::PropLibrary};
use serde_json::{json, Value};
use std::{fs, net::TcpStream, path::Path, time::Duration};
use tungstenite::{Message, WebSocket};

const WAIT: Duration = Duration::from_secs(5);
const KEY: &str = "players-tick-test";

fn multiplayer_runtime() -> Runtime {
    let host = Path::new(env!("CARGO_MANIFEST_DIR"));
    let fixtures = host.join("tests/fixtures");
    let repo = host.join("../..");
    let map = fixtures.join("town-2d.json");
    let app: Application = serde_json::from_value(json!({
        "port": 0,
        "topology_path": map,
        "prop_catalog_path": fixtures.join("props.json"),
        "legacy_prop_catalog_path": repo.join("data/props/compatibility/retired-core-20260925.json"),
        "scene_assets_path": repo.join("data/scene-assets"),
        "providers_path": fixtures.join("no-providers.json"),
        "credentials_path": fixtures.join("no-credentials.json"),
        "resident_library_path": fixtures.join("library"),
        "builtin_model_path": fixtures.join("no-builtin-model"),
        "needs_rules_path": repo.join("config/needs_rules.json"),
        "weather_rules_path": repo.join("config/weather_rules.json"),
    }))
    .unwrap();
    let args = Args {
        port: 0,
        bind: "127.0.0.1".into(),
        speed: Some(0.0),
        mode: Mode::MockLlm {
            delay: Duration::ZERO,
        },
        save_file: None,
        map_document: None,
        town_id: None,
        ready_file: None,
        connection_token: None,
        shutdown_token: None,
        stop_on_stdin_close: false,
        autosave: None,
        player_token_key: Some(KEY.into()),
    };
    let mut document: Value = serde_json::from_str(&fs::read_to_string(&map).unwrap()).unwrap();
    let hash = host::maps::hash(&document);
    document["content_hash"] = json!(hash);
    let props = PropLibrary::load(
        &app.prop_catalog_path,
        &app.legacy_prop_catalog_path,
        None,
        &document,
    )
    .unwrap();
    let setup = load_map(&app, document.to_string(), &document, &props.catalog).unwrap();
    let mut runtime = build_runtime(&app, &args, setup, props, (&map, &hash)).unwrap();
    runtime.world_settings.worldview = "居民在小镇自由生活。".into();
    runtime
}

fn connect(port: u16, query: &str) -> WebSocket<TcpStream> {
    let addr = ("127.0.0.1", port);
    let stream = TcpStream::connect(addr).unwrap();
    stream.set_read_timeout(Some(WAIT)).unwrap();
    tungstenite::client(format!("ws://127.0.0.1:{port}/{query}"), stream)
        .unwrap()
        .0
}

fn messages(socket: &mut WebSocket<TcpStream>) -> impl Iterator<Item = Value> + '_ {
    std::iter::repeat_with(move || {
        let text = socket.read().unwrap().into_text().unwrap();
        serde_json::from_str(&text).unwrap()
    })
}

#[test]
fn same_tick_player_list_query_receives_final_empty_list() {
    let mut runtime = multiplayer_runtime();
    let dir = std::env::temp_dir().join(format!("town-list-acl-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("users.json"),
        r#"{"users":[{"id":"alpha","admin":true}]}"#,
    )
    .unwrap();
    let access = crate::access::TownAccess {
        root: dir.clone(),
        town: "test-town".into(),
    };
    let (clients, events, port) = network::listen(
        "127.0.0.1",
        0,
        None,
        Some("internal".into()),
        Some(KEY.into()),
        Some(access),
        runtime.tape.clone(),
    )
    .unwrap();
    let token = player_token::sign(KEY, "alpha", "玩家_甲", "test-town", u64::MAX).unwrap();
    let mut player = connect(port, &format!("?player={token}"));
    let mut spectator = connect(port, "?session=internal");
    let command = |runtime: &mut Runtime, socket: &mut WebSocket<TcpStream>, msg: Value| {
        socket.send(Message::Text(msg.to_string())).unwrap();
        runtime.network_command(events.recv_timeout(WAIT).unwrap(), &clients);
    };
    let world_id = runtime.population.world_id.clone();

    // 模拟同一拍内的三个事件，中途不推进世界。
    command(
        &mut runtime,
        &mut player,
        json!({"type":"avatar","world_id":world_id,"request_id":"enter","command":{
            "kind":"enter","name":"阿甲","appearance":{"marker":"我","color":"#387963"}}}),
    );
    let entered = messages(&mut player)
        .find(|msg| msg["type"] == "avatar_result")
        .unwrap();
    assert_eq!(entered["ok"], true, "{entered}");
    command(&mut runtime, &mut spectator, json!({"type":"get_players"}));
    let queried = messages(&mut spectator)
        .find(|msg| msg["type"] == "players")
        .unwrap();
    assert_eq!(
        queried["players"],
        json!([{"nickname":"玩家_甲","character_name":"阿甲"}])
    );
    drop(player);
    let disconnected = events.recv_timeout(WAIT).unwrap();
    assert!(matches!(
        disconnected,
        network::NetworkEvent::Disconnected(_)
    ));
    runtime.network_command(disconnected, &clients);

    runtime.tick(&clients);
    runtime.tick(&clients);
    // 设定回执排在拍末推送之后，读取到它即可确认最终名单是否送出。
    command(
        &mut runtime,
        &mut spectator,
        json!({"type":"get_world_settings"}),
    );
    let pushes: Vec<_> = messages(&mut spectator)
        .take_while(|msg| msg["type"] != "world_settings")
        .filter(|msg| msg["type"] == "players")
        .collect();
    fs::remove_file(dir.join("users.json")).unwrap();
    fs::remove_dir(dir).unwrap();
    assert_eq!(pushes, [json!({"type":"players","players":[]})]);
}
