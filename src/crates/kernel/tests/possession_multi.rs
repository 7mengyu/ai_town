//! 多附身回归：多个居民同时被玩家接管、按 actor 的查询与操作入口、旧单玩家入口保持兼容。
//! 控制归属（附身由哪个玩家发起）也在这里覆盖：写入、查询、存档往返与旧档兼容。
//! 对应多人联机计划的 1.2、1.3（docs/plans/2026-12-02-multiplayer-town-plan.md）。
use crate::common;
use kernel::{
    avatar::{Area, Spot, Surface, WalkMap, ID},
    World, WorldSnapshot,
};
use protocol::{AvatarMode, AvatarView};
use serde_json::json;
use std::sync::Arc;

fn spot(locale: &str, x: f64, y: f64) -> Spot {
    Spot {
        locale: locale.into(),
        space: locale.into(),
        position: [x, y],
    }
}

/// 甲乙两处各有一个落脚点的小镇：阿树、老周在甲地，小禾在乙地，都交给 Agent。
fn world() -> World {
    let mut w = common::world_with(
        common::two_places(json!([])),
        600.,
        &[
            ("a", "阿树", "loc_a"),
            ("b", "小禾", "loc_b"),
            ("c", "老周", "loc_a"),
        ],
    );
    w.walk_map = Some(Arc::new(WalkMap {
        version: 1,
        svg_units_per_metre: 12.,
        metres_per_minute: 12.,
        surfaces: ["loc_a", "loc_b"]
            .into_iter()
            .map(|id| Surface {
                locale: id.into(),
                space: id.into(),
                area: Area::Rect {
                    min: [0., 0.],
                    max: [20., 20.],
                },
            })
            .collect(),
        stations: [
            ("st_a".into(), spot("loc_a", 2., 2.)),
            ("st_b".into(), spot("loc_b", 2., 2.)),
        ]
        .into(),
        ..Default::default()
    }));
    w
}

/// 两个不同的居民可以同时被附身，按 actor 的查询入口各自可见。
#[test]
fn two_residents_can_be_possessed_at_once() {
    let mut w = world();
    w.possess("a").unwrap();
    w.possess("b").unwrap();
    assert!(w.possession_of("a").is_some());
    assert!(w.possession_of("b").is_some());
    assert_eq!(
        w.possessions().map(|a| a.id.as_str()).collect::<Vec<_>>(),
        ["a", "b"]
    );
    assert!(w.possession_of("c").is_none(), "未附身的居民查不到控制");
}

/// 同一个居民不能被附身两次；失败不改变现有控制。
#[test]
fn the_same_resident_cannot_be_possessed_twice() {
    let mut w = world();
    w.possess("a").unwrap();
    w.possess("b").unwrap();
    let error = w.possess("a").unwrap_err();
    assert!(error.to_string().contains("已被附身"), "{error}");
    assert!(w.possession_of("a").is_some());
    assert_eq!(w.possessions().count(), 2);
}

/// 交还其中一个不影响另一个；交还没被附身的人返回 None 且不动别人。
#[test]
fn releasing_one_keeps_the_other_possessed() {
    let mut w = world();
    w.possess("a").unwrap();
    w.possess("b").unwrap();
    assert_eq!(w.release_possession_as("a").as_deref(), Some("a"));
    assert!(w.possession_of("a").is_none());
    assert!(w.possession_of("b").is_some());
    assert!(w.release_possession_as("a").is_none());
    assert!(w.possession_of("b").is_some());
}

/// 按 actor 的操作入口区分两个被附身者：视图各归各，移动只动指定的那个；
/// 未被玩家控制的居民不能走玩家入口。
#[test]
fn actor_scoped_apis_distinguish_possessed_residents() {
    let mut w = world();
    w.possess("a").unwrap();
    w.possess("b").unwrap();
    let view = |w: &World, id: &str| match w.avatar_view_as(id) {
        AvatarView::Present(s) => (s.actor.id.clone(), s.mode),
        other => panic!("{id} 应有玩家视图：{other:?}"),
    };
    assert_eq!(view(&w, "a"), ("a".into(), AvatarMode::Possession));
    assert_eq!(view(&w, "b"), ("b".into(), AvatarMode::Possession));

    let a_before = w.actor("a").unwrap().locus.clone();
    let b_before = w.actor("b").unwrap().locus.clone();
    w.avatar_move_as("a", [1., 0.], false, 0.04).unwrap();
    assert_ne!(w.actor("a").unwrap().locus, a_before);
    assert_eq!(w.actor("b").unwrap().locus, b_before);
    let error = w.avatar_move_as("c", [1., 0.], false, 0.04).unwrap_err();
    assert!(error.to_string().contains("玩家控制"), "{error}");
}

/// 按 actor 停止只动指定的被附身者，另一个被附身者的当前状态不变。
#[test]
fn stopping_one_player_does_not_touch_the_other() {
    let mut w = world();
    w.possess("a").unwrap();
    w.possess("b").unwrap();
    let b_state = serde_json::to_value(&w.actor("b").unwrap().current).unwrap();
    w.avatar_stop_as("a");
    assert!(w.possession_of("a").is_some());
    assert!(w.possession_of("b").is_some());
    assert_eq!(
        serde_json::to_value(&w.actor("b").unwrap().current).unwrap(),
        b_state
    );
}

/// 单个附身时旧的单玩家入口仍指向该居民：player_id、旧视图与旧交还都按当前唯一玩家工作。
#[test]
fn single_possession_keeps_single_player_entries_compatible() {
    let mut w = world();
    w.possess("a").unwrap();
    assert_eq!(w.player_id(), "a");
    assert_eq!(w.possessed().map(|a| a.id.as_str()), Some("a"));
    assert!(w.player_control().is_some());
    match w.avatar_view() {
        AvatarView::Present(s) => {
            assert_eq!(s.actor.id, "a");
            assert_eq!(s.mode, AvatarMode::Possession);
        }
        other => panic!("旧视图入口应显示被附身者：{other:?}"),
    }
    assert_eq!(w.release_possession().as_deref(), Some("a"));
    assert_eq!(w.player_id(), ID);
}

/// 多人入口把控制归属写进附身记录，单机入口不带归属；查询接口按各自记录返回。
#[test]
fn possess_by_records_the_controller_and_single_player_entry_records_none() {
    let mut w = world();
    w.possess_by("a", "player-one").unwrap();
    w.possess("b").unwrap();
    assert_eq!(w.controller_of("a"), Some("player-one"));
    assert_eq!(w.controller_of("b"), None);
    assert!(w.possession_of("b").is_some());
    assert_eq!(w.controller_of("c"), None);
}

/// 玩家标识由调用方传入，内核只校验形状：非空、至多 64 位、只用字母数字下划线连字符；
/// 非法值被拒绝且不留下控制。
#[test]
fn invalid_owner_is_rejected_without_taking_control() {
    let mut w = world();
    let long = "x".repeat(65);
    for bad in ["", "player one", "玩家甲", "p!", long.as_str()] {
        let error = w.possess_by("a", bad).unwrap_err();
        assert!(error.to_string().contains("玩家标识"), "{error}");
    }
    assert!(w.possession_of("a").is_none());
    w.possess_by("a", "player-one").unwrap();
    assert_eq!(w.controller_of("a"), Some("player-one"));
}

/// 控制归属随存档往返：拆流水、装回历史、恢复世界，归属不变；单机附身仍无归属。
#[test]
fn owner_survives_a_save_round_trip() {
    let mut w = world();
    w.possess_by("a", "player-one").unwrap();
    w.possess("b").unwrap();
    let restored = common::restore(&w, world());
    assert!(restored.possession_of("a").is_some());
    assert_eq!(restored.controller_of("a"), Some("player-one"));
    assert_eq!(restored.controller_of("b"), None);
}

/// 旧档（内核 v5）的附身记录没有归属字段：读入按无归属（单机）使用，附身照常恢复。
#[test]
fn old_save_without_owner_loads_as_single_player() {
    let mut w = world();
    w.possess_by("a", "player-one").unwrap();
    let detached = w.detach(&Default::default()).unwrap();
    let mut state = json!(detached.snapshot);
    state["schema_version"] = json!(5);
    state["actors"]["a"]["possession"]
        .as_object_mut()
        .unwrap()
        .remove("owner");
    let snapshot: WorldSnapshot = serde_json::from_value(state).unwrap();
    let mut restored = world();
    restored.restore_snapshot(snapshot).unwrap();
    assert!(restored.possession_of("a").is_some());
    assert_eq!(restored.controller_of("a"), None);
}

/// 读档同样校验归属：坏档里的非法归属被拒绝，不会静默丢弃。
#[test]
fn invalid_owner_in_a_save_is_rejected() {
    let mut w = world();
    w.possess_by("a", "player-one").unwrap();
    let detached = w.detach(&Default::default()).unwrap();
    let mut state = json!(detached.snapshot);
    state["actors"]["a"]["possession"]["owner"] = json!("not allowed");
    let snapshot: WorldSnapshot = serde_json::from_value(state).unwrap();
    let mut restored = world();
    let error = restored.restore_snapshot(snapshot).unwrap_err();
    assert!(error.to_string().contains("归属"), "{error}");
}
