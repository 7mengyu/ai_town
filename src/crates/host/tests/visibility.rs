//! 旁观可见性过滤：名册按连接裁剪 thought，录像保留完整名册。
use crate::{
    avatar::{command, state},
    support::*,
};
use flate2::read::GzDecoder;
use serde_json::{json, Value};
use std::{cell::Cell, fs, io::Read};

/// 旁观连接收到的名册中所有成员的 thought 都已去掉。
#[test]
fn spectator_roster_has_no_thought() {
    let mut town = Town::new();
    town.args = map_args(MAP_2D);
    let mut ws_a = town.start();
    let resident_a = join_id(&mut ws_a, "tpl_a");
    join_id(&mut ws_a, "tpl_b");
    // ws_b 只旁观，不附身
    let mut ws_b = connect_again(&ws_a);

    // 世界走起来，让居民产生心声
    send(
        &mut ws_a,
        json!({"type":"set_speed","request_id":"go","speed":5}),
    );
    until(&mut ws_a, |m| {
        m["type"] == "roster" && m["speed"].as_f64().unwrap_or(0.0) > 0.0
    });

    // ws_a 附身一位居民
    let base_a = state(&mut ws_a);
    let entered = command(
        &mut ws_a,
        &base_a,
        1,
        json!({"kind":"possess","resident":resident_a}),
    );
    assert_eq!(entered["ok"], true, "{entered}");

    // 等多收几份名册，确保心声有机会出现
    let rosters_seen = Cell::new(0);
    received_until(&mut ws_b, |m| {
        rosters_seen.set(rosters_seen.get() + usize::from(m["type"] == "roster"));
        rosters_seen.get() >= 10
    });

    // 旁观连接的最后一份名册：遍历所有处所所有成员，thought 必须为空
    let last = until(&mut ws_b, |m| m["type"] == "roster");
    for member in members(&last) {
        assert!(
            member.get("thought").is_none(),
            "旁观者不应看到 thought，但 {id} 带了: {thought}",
            id = member["id"],
            thought = member.get("thought").unwrap_or(&Value::Null)
        );
    }

    town.shutdown();
}

/// 控制者收到的名册中只有自己控制的那位成员的 thought 存在。
#[test]
fn controller_sees_only_own_thought() {
    let mut town = Town::new();
    town.args = map_args(MAP_2D);
    let mut ws_a = town.start();
    let resident_a = join_id(&mut ws_a, "tpl_a");
    join_id(&mut ws_a, "tpl_b");

    send(
        &mut ws_a,
        json!({"type":"set_speed","request_id":"go","speed":5}),
    );
    until(&mut ws_a, |m| {
        m["type"] == "roster" && m["speed"].as_f64().unwrap_or(0.0) > 0.0
    });

    let base_a = state(&mut ws_a);
    let entered = command(
        &mut ws_a,
        &base_a,
        1,
        json!({"kind":"possess","resident":resident_a}),
    );
    assert_eq!(entered["ok"], true, "{entered}");

    // 等多收几份名册
    let rosters_seen = Cell::new(0);
    received_until(&mut ws_a, |m| {
        rosters_seen.set(rosters_seen.get() + usize::from(m["type"] == "roster"));
        rosters_seen.get() >= 15
    });

    // 控制连接的最后一份名册：只有自己控制的成员保留 thought
    let last = until(&mut ws_a, |m| m["type"] == "roster");
    for member in members(&last) {
        if member["id"] == resident_a {
            // 自己控制的成员可能有 thought（模拟 LLM 不一定每拍产出）
        } else {
            assert!(
                member.get("thought").is_none(),
                "控制者不应看到 {id} 的 thought，但带了: {thought}",
                id = member["id"],
                thought = member.get("thought").unwrap_or(&Value::Null)
            );
        }
    }

    town.shutdown();
}

/// 录像文件保留完整名册（含所有 thought，未裁剪）。
#[test]
fn recording_preserves_full_roster_with_thoughts() {
    let mut town = Town::new();
    town.args = map_args(MAP_2D);
    let mut ws = town.start();
    let resident_a = join_id(&mut ws, "tpl_a");
    join_id(&mut ws, "tpl_b");

    let world_id = reply(&mut ws, json!({"type":"get_population"}), "population")["population"]
        ["world_id"]
        .clone();
    // 打开录像
    send(
        &mut ws,
        json!({"type":"set_recording","request_id":"rec-on","world_id":world_id,"enabled":true}),
    );
    until(&mut ws, |m| m["type"] == "world_settings_saved");

    send(
        &mut ws,
        json!({"type":"set_speed","request_id":"go","speed":5}),
    );
    until(&mut ws, |m| {
        m["type"] == "roster" && m["speed"].as_f64().unwrap_or(0.0) > 0.0
    });

    let base = state(&mut ws);
    let entered = command(
        &mut ws,
        &base,
        1,
        json!({"kind":"possess","resident":resident_a}),
    );
    assert_eq!(entered["ok"], true, "{entered}");

    // 跑一段时间
    let rosters_seen = Cell::new(0);
    received_until(&mut ws, |m| {
        rosters_seen.set(rosters_seen.get() + usize::from(m["type"] == "roster"));
        rosters_seen.get() >= 20
    });

    // 关掉录像
    send(
        &mut ws,
        json!({"type":"set_recording","request_id":"rec-off","world_id":world_id,"enabled":false}),
    );
    received_until(&mut ws, |m| m["type"] == "world_settings_saved");

    // 等存盘
    town.saved(|v| v["world_settings"]["recording"] == false);

    // 查录像列表
    let list = reply(&mut ws, json!({"type":"get_recordings"}), "recordings");
    let reels = list["reels"].as_array().unwrap();
    assert!(!reels.is_empty(), "应该至少有一卷录像");
    let reel_id = reels[0]["id"].as_str().unwrap();

    // 读录像文件，检查名册里的 thought 字段未被裁剪
    let recordings = town.save().with_file_name("recordings");
    let reel_dir = recordings.join(reel_id);
    let lines = reel_lines(&reel_dir);
    let mut found_roster_with_thought = false;
    for line in &lines {
        // 完整名册 (k) 或变动 (d) 中查找 thought
        if line["k"].is_object() {
            // 完整名册：遍历 members
            for member in members(&line["k"]) {
                if member.get("thought").is_some() {
                    found_roster_with_thought = true;
                    break;
                }
            }
        } else if let Some(m_obj) = line["d"].get("m").and_then(|v| v.as_object()) {
            // 变动中的成员: 检查是否有 thought 字段
            for (_id, member) in m_obj {
                if member.get("thought").is_some() {
                    found_roster_with_thought = true;
                    break;
                }
            }
        }
        if found_roster_with_thought {
            break;
        }
    }
    assert!(
        found_roster_with_thought,
        "录像中应保留未裁剪的完整名册（含 thought），但未找到任何带 thought 的成员"
    );

    town.shutdown();
}

/// 从录像目录读取全部行
pub(super) fn reel_lines(dir: &std::path::Path) -> Vec<Value> {
    let mut lines = Vec::new();
    for entry in fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        let name = path.file_name().unwrap().to_string_lossy();
        if !name.ends_with(".jsonl") && !name.ends_with(".jsonl.gz") {
            continue;
        }
        let text = if name.ends_with(".gz") {
            let file = fs::File::open(&path).unwrap();
            let mut decoder = GzDecoder::new(file);
            let mut buf = Vec::new();
            decoder.read_to_end(&mut buf).unwrap();
            buf
        } else {
            fs::read(&path).unwrap()
        };
        for line in text.split(|b| *b == b'\n').filter(|l| !l.is_empty()) {
            if let Ok(v) = serde_json::from_slice::<Value>(line) {
                lines.push(v);
            }
        }
    }
    lines
}
