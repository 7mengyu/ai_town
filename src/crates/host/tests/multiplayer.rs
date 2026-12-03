//! 多连接多人控制：各连接附身不同村民、同目标互斥、移动互不影响、断线互不干扰、重连接回。
use crate::{
    avatar::{command, state},
    support::*,
};
use serde_json::json;
use std::time::Duration;

#[test]
fn two_connections_each_possess_a_different_resident_and_move_independently() {
    let mut town = Town::new();
    town.args = map_args(MAP_2D);
    let mut ws_a = town.start();
    let resident_a = join_id(&mut ws_a, "tpl_a");
    let resident_b = join_id(&mut ws_a, "tpl_b");
    // 第三位居民留给 AI：名册上无人控制。
    let resident_c = join_id(&mut ws_a, "tpl_c");
    let mut ws_b = connect_again(&ws_a);

    // 第二个连接先附身居民乙，第一个连接随后附身居民甲，都应成功。
    let base_b = state(&mut ws_b);
    let entered_b = command(
        &mut ws_b,
        &base_b,
        1,
        json!({"kind":"possess","resident":resident_b}),
    );
    assert_eq!(entered_b["ok"], true, "{entered_b}");
    let s_b = entered_b["state"].clone();
    assert_eq!(s_b["controlled"], true);
    assert_eq!(s_b["actor"]["id"], resident_b);

    let base_a = state(&mut ws_a);
    let entered_a = command(
        &mut ws_a,
        &base_a,
        1,
        json!({"kind":"possess","resident":resident_a}),
    );
    assert_eq!(entered_a["ok"], true, "{entered_a}");
    let s_a = entered_a["state"].clone();
    assert_eq!(s_a["controlled"], true);
    assert_eq!(s_a["actor"]["id"], resident_a);

    // 世界走起来，两位玩家才动得了。
    send(
        &mut ws_a,
        json!({"type":"set_speed","request_id":"test-set-speed","speed":1}),
    );
    let roster = until(&mut ws_a, |m| m["type"] == "roster" && m["speed"] == 1.0);

    // 名册标明控制者：附身的两位带 host 的连接 owner，没附身的阿丙不带这个键。
    let member = |id: &str| {
        members(&roster)
            .into_iter()
            .find(|m| m["id"] == id)
            .unwrap_or_else(|| panic!("名册里没有 {id}"))
    };
    assert_eq!(member(&resident_a)["controlled_by"], "c1");
    assert_eq!(member(&resident_b)["controlled_by"], "c2");
    assert!(
        member(&resident_c)
            .as_object()
            .unwrap()
            .get("controlled_by")
            .is_none(),
        "无人控制的居民不应带 controlled_by"
    );

    // A 沿东走，B 的视角里自己的村民不动：两个控制的输入互不串线。
    let old_a = s_a["actor"]["locus"].clone();
    send(
        &mut ws_a,
        json!({"type":"avatar_input","world_id":s_a["world_id"],"epoch":s_a["epoch"],
            "sequence":1,"navigation_revision":s_a["navigation_revision"],"direction":[1,0]}),
    );
    until(&mut ws_a, |m| {
        m["type"] == "avatar_state" && m["state"]["actor"]["locus"] != old_a
    });
    let b_view = command(&mut ws_b, &s_b, 2, json!({"kind":"view"}))["state"].clone();
    assert_eq!(b_view["controlled"], true, "{b_view}");
    assert_eq!(b_view["actor"]["id"], resident_b);
    assert_eq!(b_view["actor"]["locus"], s_b["actor"]["locus"]);

    // B 沿北走：B 自己的位置变化，A 的位置保持 A 走到的地方。
    let old_b = b_view["actor"]["locus"].clone();
    send(
        &mut ws_b,
        json!({"type":"avatar_input","world_id":s_b["world_id"],"epoch":s_b["epoch"],
            "sequence":1,"navigation_revision":s_b["navigation_revision"],"direction":[0,-1]}),
    );
    until(&mut ws_b, |m| {
        m["type"] == "avatar_state" && m["state"]["actor"]["locus"] != old_b
    });
    let a_view = command(&mut ws_a, &s_a, 2, json!({"kind":"view"}))["state"].clone();
    assert_eq!(a_view["controlled"], true, "{a_view}");
    assert_eq!(a_view["actor"]["id"], resident_a);
    assert_ne!(a_view["actor"]["locus"], old_a);

    // 断开 A：B 的控制不受影响；A 凭恢复令牌在新连接上接回自己的村民。
    let token = s_a["resume_token"].clone();
    drop(ws_a);
    std::thread::sleep(Duration::from_millis(200));
    let b_after = command(&mut ws_b, &s_b, 3, json!({"kind":"view"}))["state"].clone();
    assert_eq!(b_after["controlled"], true, "{b_after}");
    assert_eq!(b_after["actor"]["id"], resident_b);

    let mut ws_c = connect_again(&ws_b);
    let base_c = state(&mut ws_c);
    let resumed = command(
        &mut ws_c,
        &base_c,
        1,
        json!({"kind":"resume","token":token}),
    );
    assert_eq!(resumed["ok"], true, "重连后应凭令牌接回：{resumed}");
    assert_eq!(resumed["state"]["actor"]["id"], resident_a);

    // 各自收尾：一个连接交还不影响另一个。
    assert_eq!(
        command(&mut ws_c, &resumed["state"], 2, json!({"kind":"leave"}))["ok"],
        true
    );
    assert_eq!(
        command(&mut ws_b, &s_b, 4, json!({"kind":"leave"}))["ok"],
        true
    );
    town.shutdown();
}

#[test]
fn world_keeps_running_while_two_players_hold_control() {
    let mut town = Town::new();
    town.args = map_args(MAP_2D);
    let mut ws_a = town.start();
    let resident_a = join_id(&mut ws_a, "tpl_a");
    let resident_b = join_id(&mut ws_a, "tpl_b");
    let mut ws_b = connect_again(&ws_a);

    let base_b = state(&mut ws_b);
    let entered_b = command(
        &mut ws_b,
        &base_b,
        1,
        json!({"kind":"possess","resident":resident_b}),
    );
    assert_eq!(entered_b["ok"], true, "{entered_b}");
    let base_a = state(&mut ws_a);
    let entered_a = command(
        &mut ws_a,
        &base_a,
        1,
        json!({"kind":"possess","resident":resident_a}),
    );
    assert_eq!(entered_a["ok"], true, "{entered_a}");

    // 两个人同时控制角色时世界照常推进，不因有人持控而停下。
    send(
        &mut ws_a,
        json!({"type":"set_speed","request_id":"multiplayer-speed","speed":1}),
    );
    let first = until(&mut ws_a, |m| m["type"] == "roster" && m["speed"] == 1.0)["sim_minutes"]
        .as_f64()
        .unwrap();
    let later = until(&mut ws_a, |m| {
        m["type"] == "roster"
            && m["sim_minutes"]
                .as_f64()
                .is_some_and(|minutes| minutes > first + 0.5)
    })["sim_minutes"]
        .as_f64()
        .unwrap();
    assert!(later > first + 0.5, "{first} -> {later}");
    town.shutdown();
}

#[test]
fn second_connection_possessing_the_same_resident_gets_occupied() {
    let mut town = Town::new();
    town.args = map_args(MAP_2D);
    let mut ws_a = town.start();
    let resident = join_id(&mut ws_a, "tpl_b");
    let mut ws_b = connect_again(&ws_a);

    let base_a = state(&mut ws_a);
    let entered = command(
        &mut ws_a,
        &base_a,
        1,
        json!({"kind":"possess","resident":resident}),
    );
    assert_eq!(entered["ok"], true, "{entered}");

    // 另一个连接附身同一村民：明确的占用错误，控制者不受影响。
    let base_b = state(&mut ws_b);
    let rejected = command(
        &mut ws_b,
        &base_b,
        1,
        json!({"kind":"possess","resident":resident}),
    );
    assert_eq!(rejected["ok"], false);
    assert_eq!(rejected["code"], "occupied", "{rejected}");

    let s = entered["state"].clone();
    let stop = command(&mut ws_a, &s, 2, json!({"kind":"stop"}));
    assert_eq!(stop["ok"], true, "{stop}");
    assert_eq!(
        command(&mut ws_a, &s, 3, json!({"kind":"leave"}))["ok"],
        true
    );
    town.shutdown();
}
