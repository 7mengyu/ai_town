//! 新建角色进世界（T3.3）：管理服务的受信连接从角色库创建居民，玩家附身、离开交还 AI、再收回。
use crate::{
    avatar::{command, state},
    support::*,
};
use serde_json::{json, Value};
use std::net::TcpStream;
use tungstenite::{Message, WebSocket};

const KEY: &str = "test-key";

/// 多人世界：配了玩家 token 密钥和内部会话口令，普通连接（带 session、没有 player 参数）
/// 就是管理服务的受信连接。
fn multiplayer_town() -> Town {
    let mut town = Town::new();
    town.args = map_args(MAP_2D);
    town.args.extend(["--player-token-key".into(), KEY.into()]);
    town.configure_members(
        "test-town",
        "",
        &[
            "player-alpha",
            "player-beta",
            "player-gamma",
            "player-pages",
            "player-other",
            "player-status",
        ],
    );
    town.session = Some("test-session".into());
    town
}

fn template(ws: &mut WebSocket<TcpStream>, template_id: &str) -> Value {
    reply(
        ws,
        json!({"type":"get_resident_template","template_id":template_id}),
        "resident_template",
    )["template"]
        .clone()
}

fn world_id(ws: &mut WebSocket<TcpStream>) -> Value {
    reply(ws, json!({"type":"get_population"}), "population")["population"]["world_id"].clone()
}

/// 受信连接按管理服务的协议新建角色，等 character_created 回执。
fn create(
    ws: &mut WebSocket<TcpStream>,
    template: &Value,
    world_id: &Value,
    name: Option<&str>,
    player_id: &str,
) -> Value {
    let request_id = format!(
        "char-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let mut message = json!({
        "type":"create_player_character",
        "request_id":request_id,
        "world_id":world_id,
        "player_id":player_id,
        "template_id":template["template_id"],
        "template_version":template["version"],
        "template":template,
    });
    if let Some(name) = name {
        message["name"] = json!(name);
    }
    send(ws, message);
    until(ws, |m| {
        m["type"] == "character_created" && m["request_id"] == request_id
    })
}

#[test]
fn trusted_create_joins_and_the_player_can_possess() {
    let mut town = multiplayer_town();
    let mut ws = town.start();
    let tpl = template(&mut ws, "tpl_b");
    let world = world_id(&mut ws);
    let created = create(&mut ws, &tpl, &world, Some("新来的"), "player-alpha");
    assert_eq!(created["ok"], true, "{created}");
    let resident = created["resident_id"]
        .as_str()
        .expect("应带回居民编号")
        .to_string();
    assert_eq!(created["name"], "新来的");

    // 居民已进入人口与名册。
    let population =
        reply(&mut ws, json!({"type":"get_population"}), "population")["population"].clone();
    assert!(
        population["residents"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["id"] == resident.as_str()),
        "{population}"
    );

    let mut player = connect_player(&ws, KEY, "player-alpha");
    let base = state(&mut player);
    let entered = command(
        &mut player,
        &base,
        1,
        json!({"kind":"possess","resident":resident}),
    );
    assert_eq!(entered["ok"], true, "{entered}");

    // 名册把控制归属写成玩家 id。
    let roster = until(&mut ws, |m| {
        m["type"] == "roster"
            && members(m).iter().any(|member| {
                member["id"] == resident.as_str() && member["controlled_by"] == "player-alpha"
            })
    });
    let member = members(&roster)
        .into_iter()
        .find(|member| member["id"] == resident.as_str())
        .expect("名册里应有新建的居民");
    assert_eq!(member["controlled_by"], "player-alpha");
    town.shutdown();
}

#[test]
fn player_direct_creates_and_library_changes_are_rejected() {
    let mut town = multiplayer_town();
    let mut ws = town.start();
    let tpl = template(&mut ws, "tpl_b");
    let world = world_id(&mut ws);
    let mut player = connect_player(&ws, KEY, "player-beta");

    // 玩家不能直接让 host 新建角色。
    let denied = create(&mut player, &tpl, &world, None, "player-beta");
    assert_eq!(denied["ok"], false, "{denied}");
    assert!(
        denied["message"]
            .as_str()
            .unwrap_or_default()
            .contains("管理"),
        "{denied}"
    );

    // 玩家也不能直接加入居民或改角色库。
    let joined = join(&mut player, "tpl_c", None);
    assert_eq!(joined["ok"], false, "{joined}");
    assert!(
        joined["message"]
            .as_str()
            .unwrap_or_default()
            .contains("管理员"),
        "{joined}"
    );
    let saved = reply(
        &mut player,
        json!({"type":"save_resident_template","request_id":"deny-save","fields":tpl["fields"]}),
        "template_saved",
    );
    assert_eq!(saved["ok"], false, "{saved}");
    let generated = reply(
        &mut player,
        json!({"type":"generate_resident_template","request_id":"deny-generate","brief":"一个爱种花的邮差"}),
        "template_generated",
    );
    assert_eq!(generated["ok"], false, "{generated}");
    town.shutdown();
}

#[test]
fn admin_adds_ai_residents_after_creating_a_personal_character_and_loses_access_when_demoted() {
    let mut town = multiplayer_town();
    let model = json!({"provider":"fixture","model":"selected-model"});
    town.write("config/providers.json", json!({"active":model,"providers":[{
        "id":"fixture","name":"测试模型","base_url":"http://127.0.0.1:1","model":"selected-model"
    }]}));
    town.write(
        "users.json",
        json!({"users":[
            {"id":"player-admin","admin":true,"disabled":false},
            {"id":"player-beta","admin":false,"disabled":false}
        ]}),
    );
    town.write(
        "towns/test-town/members.json",
        json!({"owner":"player-beta",
            "members":[{"user":"player-admin"},{"user":"player-beta"}]
        }),
    );
    let mut trusted = town.start();
    let tpl = template(&mut trusted, "tpl_a");
    let world = world_id(&mut trusted);
    let personal = create(&mut trusted, &tpl, &world, None, "player-admin");
    assert_eq!(personal["ok"], true, "{personal}");
    let mut admin = connect_player(&trusted, KEY, "player-admin");
    let mut owner = connect_player(&trusted, KEY, "player-beta");
    let denied = join(&mut owner, "tpl_b", None);
    assert_eq!(denied["ok"], false, "{denied}");
    assert!(denied["message"].as_str().unwrap().contains("管理员"));
    for id in ["tpl_b", "tpl_c"] {
        let joined = join_as(&mut admin, id, None, Some(model.clone()));
        assert_eq!(joined["ok"], true, "{joined}");
    }
    let population = reply(&mut admin, json!({"type":"get_population"}), "population");
    let residents = population["population"]["residents"].as_array().unwrap();
    assert_eq!(residents.len(), 3);
    assert!(residents.iter().any(|r| r["id"] == personal["resident_id"]));
    assert!(residents
        .iter()
        .filter(|r| r["id"] != personal["resident_id"])
        .all(|r| r["model"] == model));

    let saved = json!({"type":"save_resident_template","request_id":"custom",
        "fields":{ "name":"新居民", "intro":"管理员新建" }});
    assert_eq!(
        reply(&mut owner, saved.clone(), "template_saved")["ok"],
        false
    );
    assert_eq!(
        reply(&mut admin, saved.clone(), "template_saved")["ok"],
        true
    );
    let before = reply(
        &mut trusted,
        json!({"type":"get_resident_library","filter":{}}),
        "resident_library",
    )["templates"]
        .clone();
    // 已连接的管理员降级后，下一次命令按服务端当前身份重新校验。
    town.write(
        "users.json",
        json!({"users":[
            {"id":"player-admin","admin":false,"disabled":false},
            {"id":"player-beta","admin":false,"disabled":false}
        ]}),
    );
    // 网络层也会因角色变化断开旧连接；无论先拒绝还是先断开，都不能继续管理。
    if admin.send(Message::Text(saved.to_string())).is_ok() {
        while let Ok(message) = admin.read() {
            if let Message::Text(text) = message {
                let message: Value = serde_json::from_str(&text).unwrap();
                if message["type"] == "template_saved" {
                    assert_eq!(message["ok"], false, "{message}");
                    break;
                }
            }
        }
    }
    let mut demoted = connect_player(&trusted, KEY, "player-admin");
    assert_eq!(reply(&mut demoted, saved, "template_saved")["ok"], false);
    assert_eq!(
        reply(
            &mut trusted,
            json!({"type":"get_resident_library","filter":{}}),
            "resident_library"
        )["templates"],
        before
    );
    town.shutdown();
}

#[test]
fn leaving_hands_the_character_back_to_ai_and_it_can_be_taken_again() {
    let mut town = multiplayer_town();
    let mut ws = town.start();
    let tpl = template(&mut ws, "tpl_c");
    let world = world_id(&mut ws);
    let created = create(&mut ws, &tpl, &world, None, "player-gamma");
    assert_eq!(created["ok"], true, "{created}");
    let resident = created["resident_id"].as_str().unwrap().to_string();
    assert_eq!(created["name"], tpl["fields"]["name"], "{created}");

    let mut player = connect_player(&ws, KEY, "player-gamma");
    let base = state(&mut player);
    let entered = command(
        &mut player,
        &base,
        1,
        json!({"kind":"possess","resident":resident}),
    );
    assert_eq!(entered["ok"], true, "{entered}");
    let held = entered["state"].clone();
    let left = command(&mut player, &held, 2, json!({"kind":"leave"}));
    assert_eq!(left["ok"], true, "{left}");

    // 居民还在世界里，只是不再由这名玩家控制。
    let population =
        reply(&mut ws, json!({"type":"get_population"}), "population")["population"].clone();
    assert!(
        population["residents"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["id"] == resident.as_str()),
        "{population}"
    );
    let status = reply(
        &mut ws,
        json!({"type":"get_resident_status","request_id":"status-1","resident_id":resident}),
        "resident_status",
    );
    assert_eq!(status["exists"], true, "{status}");
    assert_eq!(status["alive"], true, "{status}");

    // 收回到这名玩家：重连窗口内凭自己的连接再附身。
    let base = state(&mut player);
    let again = command(
        &mut player,
        &base,
        1,
        json!({"kind":"possess","resident":resident}),
    );
    assert_eq!(again["ok"], true, "离开后应能重新收回：{again}");

    let missing = reply(
        &mut ws,
        json!({"type":"get_resident_status","request_id":"status-2","resident_id":"nobody"}),
        "resident_status",
    );
    assert_eq!(missing["exists"], false, "{missing}");
    assert_eq!(missing["alive"], false, "{missing}");
    town.shutdown();
}

/// 死亡的居民仍在世界里（尸体留在人口中），状态只回报 exists: true、alive: false。
#[test]
fn dead_resident_status_keeps_the_corpse_and_reports_not_alive() {
    let mut town = multiplayer_town();
    let mut ws = town.start();
    let tpl = template(&mut ws, "tpl_b");
    let world = world_id(&mut ws);
    let created = create(&mut ws, &tpl, &world, None, "player-dead");
    assert_eq!(created["ok"], true, "{created}");
    let resident = created["resident_id"].as_str().unwrap().to_string();

    // 存档里把这位居民改成死亡（set_resident_body 明确拒绝 health 0）。
    town.shutdown();
    drop(ws);
    let mut save = read_json(&town.save());
    let needs = &mut save["world"]["actors"][&resident]["needs"];
    needs["health"]["value"] = json!(0.0);
    needs["body"]["dead"] = json!(true);
    std::fs::write(town.save(), serde_json::to_vec(&save).unwrap()).unwrap();

    let mut ws = town.start();
    let status = reply(
        &mut ws,
        json!({"type":"get_resident_status","request_id":"status-dead","resident_id":resident}),
        "resident_status",
    );
    assert_eq!(status["exists"], true, "{status}");
    assert_eq!(status["alive"], false, "{status}");
    let population =
        reply(&mut ws, json!({"type":"get_population"}), "population")["population"].clone();
    assert!(
        population["residents"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["id"] == resident.as_str()),
        "尸体不应被移除：{population}"
    );
    town.shutdown();
}

/// 同一玩家开两个页面：一个页面附身成功后，另一个页面不能再附身别的居民；
/// 原来那个页面继续控制，别的玩家也不受影响。
#[test]
fn a_player_cannot_control_two_residents_from_two_pages() {
    let mut town = multiplayer_town();
    let mut ws = town.start();
    let first_tpl = template(&mut ws, "tpl_b");
    let second_tpl = template(&mut ws, "tpl_c");
    let world = world_id(&mut ws);
    let first = create(&mut ws, &first_tpl, &world, None, "player-pages")["resident_id"]
        .as_str()
        .unwrap()
        .to_string();
    let second = create(&mut ws, &second_tpl, &world, None, "player-pages")["resident_id"]
        .as_str()
        .unwrap()
        .to_string();

    let mut page = connect_player(&ws, KEY, "player-pages");
    let base = state(&mut page);
    let held = command(
        &mut page,
        &base,
        1,
        json!({"kind":"possess","resident":first}),
    );
    assert_eq!(held["ok"], true, "{held}");
    let held = held["state"].clone();

    // 同一玩家身份的第二个页面想控制另一位居民：拒绝，并说明已在别处控制。
    let mut other_page = connect_player(&ws, KEY, "player-pages");
    let other_base = state(&mut other_page);
    let denied = command(
        &mut other_page,
        &other_base,
        1,
        json!({"kind":"possess","resident":second}),
    );
    assert_eq!(denied["ok"], false, "{denied}");
    assert_eq!(denied["code"], "occupied", "{denied}");
    assert!(
        denied["message"]
            .as_str()
            .unwrap_or_default()
            .contains("另一个页面"),
        "{denied}"
    );

    // 第一个页面仍在控制第一位居民。
    let heartbeat = command(&mut page, &held, 2, json!({"kind":"heartbeat"}));
    assert_eq!(heartbeat["ok"], true, "{heartbeat}");

    // 换个玩家身份就能控制第二位居民，说明拒绝没有把目标锁死。
    let mut other_player = connect_player(&ws, KEY, "player-other");
    let other_player_base = state(&mut other_player);
    let taken = command(
        &mut other_player,
        &other_player_base,
        1,
        json!({"kind":"possess","resident":second}),
    );
    assert_eq!(taken["ok"], true, "{taken}");
    town.shutdown();
}

/// 角色状态查询只给管理服务的受信连接：玩家连接只拿到带请求编号的错误。
#[test]
fn player_connections_cannot_query_resident_status() {
    let mut town = multiplayer_town();
    let mut ws = town.start();
    let tpl = template(&mut ws, "tpl_b");
    let world = world_id(&mut ws);
    let resident = create(&mut ws, &tpl, &world, None, "player-status")["resident_id"]
        .as_str()
        .unwrap()
        .to_string();

    // 受信连接照常查到。
    let status = reply(
        &mut ws,
        json!({"type":"get_resident_status","request_id":"status-trusted","resident_id":resident}),
        "resident_status",
    );
    assert_eq!(status["request_id"], "status-trusted", "{status}");
    assert_eq!(status["exists"], true, "{status}");

    // 玩家连接被拒，回执带请求编号，也不泄露角色状态。
    let mut player = connect_player(&ws, KEY, "player-status");
    send(
        &mut player,
        json!({"type":"get_resident_status","request_id":"status-player","resident_id":resident}),
    );
    let received = received_until(&mut player, |m| {
        m["type"] == "error" && m["request_id"] == "status-player"
    });
    let denied = received.last().expect("应收到错误回执");
    assert_eq!(
        denied["message"], "只有管理服务可以查询角色状态",
        "{denied}"
    );
    assert!(
        received.iter().all(|m| m["type"] != "resident_status"),
        "玩家不应收到角色状态：{received:?}"
    );
    town.shutdown();
}

/// 只配玩家 token 密钥、没有内部会话口令时，匿名连接不能被当成管理服务的受信连接。
#[test]
fn anonymous_connection_cannot_create_a_character_without_an_internal_session() {
    let mut town = Town::new();
    town.args = map_args(MAP_2D);
    town.args.extend(["--player-token-key".into(), KEY.into()]);
    town.setup = false;
    let mut ws = town.start();
    let tpl = template(&mut ws, "tpl_b");
    let world = world_id(&mut ws);

    let denied = create(&mut ws, &tpl, &world, None, "anonymous");
    assert_eq!(denied["ok"], false, "{denied}");
    assert!(
        denied["message"]
            .as_str()
            .unwrap_or_default()
            .contains("只有管理服务可以新建角色"),
        "{denied}"
    );
    town.shutdown();
}
