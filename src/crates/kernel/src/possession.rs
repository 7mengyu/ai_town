//! 玩家控制权；居民身份、身体和经历始终由原系统保存。
use crate::{
    actor::Actor,
    avatar::{self, Spot},
    error::{KernelError, Result},
    World, WorldSnapshot,
};
use protocol::At;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// 一个控制纪元里保留的操作回执数：写入时淘汰编号最小的，读档按同一上限校验。
pub const RECEIPT_LIMIT: usize = 64;
/// 每人保留的玩家行为来源记录数：写入时丢掉最早的，读档按同一上限校验。
pub const PLAYER_EVENT_LIMIT: usize = 500;
/// 控制归属标识的字节上限；字符集限 ASCII，字节数即字符数。
const OWNER_MAX_BYTES: usize = 64;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Control {
    #[serde(default)]
    pub awaiting_arrival: bool,
    pub epoch: String,
    pub last_sequence: u64,
    #[serde(deserialize_with = "read_receipts")]
    pub receipts: BTreeMap<u64, Value>,
    pub drop_station: Option<String>,
    /// 控制归属：这次附身由哪个玩家发起。玩家标识由调用方传入，内核只校验与记录，
    /// 不生成。旧存档没有这一项，按单机（无归属）读入；单机入口写出的存档同样不带。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
}

/// 玩家标识的合法形状：非空、至多 64 位、只用 ASCII 字母数字下划线连字符。
fn check_owner(owner: &str) -> Result<()> {
    ensure!(
        !owner.is_empty()
            && owner.len() <= OWNER_MAX_BYTES
            && owner
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-'),
        KernelError::action("玩家标识须为 1-64 位字母数字下划线或连字符")
    );
    Ok(())
}

impl Control {
    /// 按控制纪元与操作编号查回执：处理过的返回原回执，新编号返回 None，过期编号报错。
    pub fn receipt(&self, epoch: &str, sequence: u64) -> Result<Option<Value>> {
        ensure!(self.epoch == epoch, KernelError::action("控制权已失效"));
        if let Some(v) = self.receipts.get(&sequence) {
            return Ok(Some(v.clone()));
        }
        ensure!(
            sequence > self.last_sequence,
            KernelError::action("操作编号已过期，请刷新状态")
        );
        Ok(None)
    }

    /// 换一个控制纪元：操作编号从头计，旧回执作废。
    pub(crate) fn reset(&mut self, epoch: String) {
        self.epoch = epoch;
        self.last_sequence = 0;
        self.receipts.clear();
    }

    /// 记下一条回执；超过上限时淘汰编号最小的。
    pub(crate) fn remember(&mut self, sequence: u64, receipt: Value) {
        self.last_sequence = sequence;
        self.receipts.insert(sequence, receipt);
        while self.receipts.len() > RECEIPT_LIMIT {
            self.receipts.pop_first();
        }
    }

    /// 回执账本合法：不超过上限，编号都不大于最后处理的编号。
    pub(crate) fn receipts_valid(&self) -> bool {
        self.receipts.len() <= RECEIPT_LIMIT
            && self.receipts.keys().all(|n| *n <= self.last_sequence)
    }
}

// serde 的 flatten 中间表示不会把 JSON 对象键自动转成整数。
fn read_receipts<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<BTreeMap<u64, Value>, D::Error> {
    BTreeMap::<String, Value>::deserialize(d)?
        .into_iter()
        .map(|(key, value)| {
            key.parse::<u64>()
                .map(|key| (key, value))
                .map_err(serde::de::Error::custom)
        })
        .collect()
}

/// 仪器记录，不进入角色观察、日记或记忆；事实仍由原动作/聊天系统产生。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerEvent {
    pub at: f64,
    pub cursor: u64,
    pub command: Value,
}

impl Actor {
    /// 只能接管在场、交给 Agent、能行动也能走路、还没被别人接管的居民。
    fn check_possessable(&self) -> Result<()> {
        ensure!(
            !self.is_avatar() && self.actions.agent_controlled && self.present(),
            KernelError::action("目标不是在场居民")
        );
        ensure!(
            self.possession.is_none(),
            KernelError::action("该村民已被附身")
        );
        ensure!(
            !self.needs.incapacitated() && self.needs.can_move(),
            KernelError::action(self.needs.limitation())
        );
        Ok(())
    }

    /// 玩家接管：保留已经开始的身体活动和聊天，只结算尚未执行的旧安排。在路上时等到达再
    /// 交给玩家（awaiting_arrival）；否则位置换成行走地图上的自由位置。
    /// `owner` 是控制归属（多人联机的玩家标识，单机为 None）。
    fn begin_possession(
        &mut self,
        now: f64,
        waiting: bool,
        spot: Option<Spot>,
        owner: Option<String>,
    ) {
        if !waiting && (self.current.is_travel() || self.free_walk.is_some()) {
            self.interrupt_actions(now, "停止行走");
            self.reset_idle(now, false);
        } else if self.current.action.is_some() {
            // 回执必须按原动作顺序结算；当前动作完成时取消尾部，绝不执行旧队列。
            self.actions.cancel_after_current = true;
        } else {
            self.interrupt_actions(now, "重新安排，取消尚未开始的步骤");
        }
        self.actions.bump_revision();
        self.possession = Some(Control {
            awaiting_arrival: waiting,
            owner,
            ..Default::default()
        });
        if let Some(spot) = spot {
            self.locus = spot.locus();
        }
    }

    /// 玩家行为记录不超过上限，时刻和日志游标都不晚于当前。
    fn player_events_valid(&self, now: f64) -> bool {
        self.player_events.len() <= PLAYER_EVENT_LIMIT
            && self
                .player_events
                .iter()
                .all(|e| e.at.is_finite() && e.at <= now && e.cursor <= self.journal.cursor())
    }

    /// 记一条玩家行为来源；超过上限时丢掉最早的。
    fn record_player_event(&mut self, at: f64, command: Value) {
        self.player_events.push(PlayerEvent {
            at,
            cursor: self.journal.cursor(),
            command,
        });
        if self.player_events.len() > PLAYER_EVENT_LIMIT {
            self.player_events.remove(0);
        }
    }
}

impl World {
    pub fn record_player_event(&mut self, id: &str, command: Value) {
        let at = self.minutes;
        if let Some(a) = self.actors.get_mut(id) {
            a.record_player_event(at, command);
        }
    }

    /// 兼容入口：第一个被附身者。只用于单玩家路径（host 的旧租约与单机模式）；
    /// 多人联机按 actor 查询（`possession_of`、`possessions`），不要依赖此方法。
    pub fn possessed(&self) -> Option<&Actor> {
        self.actors.values().find(|a| a.possession.is_some())
    }

    /// 当前全部被附身者，按人物表顺序；同一个居民只出现一次。
    pub fn possessions(&self) -> impl Iterator<Item = &Actor> {
        self.actors.values().filter(|a| a.possession.is_some())
    }

    /// 指定居民的附身记录；没被附身（包括化身）返回 None。
    pub fn possession_of(&self, id: &str) -> Option<&Control> {
        self.actors.get(id)?.possession.as_ref()
    }

    /// 控制归属：这个被附身者由哪个玩家控制；单机附身与未被附身都返回 None。
    pub fn controller_of(&self, id: &str) -> Option<&str> {
        self.actors.get(id)?.possession.as_ref()?.owner.as_deref()
    }

    /// 兼容入口：当前唯一玩家的控制目标编号（第一个被附身者，否则是化身）。
    /// 只用于单玩家路径；多人联机的命令入口显式传 actor（`avatar_*_as`）。
    pub fn player_id(&self) -> &str {
        self.possessed().map_or(avatar::ID, |a| a.id.as_str())
    }
    /// 兼容入口：当前唯一玩家的控制账本；多人联机用 `Actor::control` 按 actor 读取。
    pub fn player_control(&self) -> Option<&Control> {
        self.actors.get(self.player_id())?.control()
    }
    pub(crate) fn player_control_mut(&mut self) -> Option<&mut Control> {
        let id = self.player_id().to_owned();
        self.actors.get_mut(&id)?.control_mut()
    }

    /// 按 actor 的玩家命令入口共用：目标必须是在册的玩家控制目标（化身或被附身者），
    /// 防止陈旧的连接编号驱动仍由 Agent 控制的居民。
    pub(crate) fn check_player_control(&self, id: &str) -> Result<()> {
        let a = self
            .actors
            .get(id)
            .ok_or_else(|| KernelError::NoSuchActor(id.into()))?;
        ensure!(
            a.player_controlled(),
            KernelError::action("目标不是玩家控制的人")
        );
        Ok(())
    }

    /// 单机入口：不带控制归属的附身，旧存档与单机路径保持一致。
    pub fn possess(&mut self, id: &str) -> Result<()> {
        self.possess_with_owner(id, None)
    }

    /// 多人入口：带控制归属的附身。玩家标识由调用方传入（host 的连接身份），内核只校验与记录。
    pub fn possess_by(&mut self, id: &str, owner: &str) -> Result<()> {
        check_owner(owner)?;
        self.possess_with_owner(id, Some(owner.to_owned()))
    }

    fn possess_with_owner(&mut self, id: &str, owner: Option<String>) -> Result<()> {
        // 多人联机允许多个居民同时被附身，同一居民只能被附身一次（见 check_possessable）。
        // 化身是单玩家形态：它还在场时按单机规则拒绝接管，多人路径不创建化身。
        ensure!(
            !self.avatar().is_some_and(|a| a.present()),
            KernelError::action("请先退出化身")
        );
        let a = self
            .actors
            .get(id)
            .ok_or_else(|| KernelError::NoSuchActor(id.into()))?;
        a.check_possessable()?;
        ensure!(
            self.walk_map.is_some(),
            KernelError::navigation("此处没有手动行走地图")
        );
        let waiting = matches!(a.locus.at, At::Transit { .. });
        let spot = self.actor_spot(id);
        ensure!(
            waiting || spot.is_some(),
            KernelError::navigation("当前位置无法接管")
        );
        let now = self.minutes;
        self.actor_mut(id)
            .begin_possession(now, waiting, spot, owner);
        // 同行里被接管的跟随者改由玩家自己走
        self.sync_walk_member(id);
        Ok(())
    }
    /// 附身等待到达的村民已经走到可以交给玩家的位置：`activate_possession` 会生效。
    pub fn possession_arrived(&self) -> bool {
        self.possessed()
            .is_some_and(|a| self.possession_arrived_as(&a.id))
    }
    /// 按 actor 的到达判断：这个人被附身、在等到达，而且已经走到可交付的位置。
    pub fn possession_arrived_as(&self, id: &str) -> bool {
        self.actors
            .get(id)
            .filter(|a| a.possession.as_ref().is_some_and(|c| c.awaiting_arrival))
            .is_some_and(|a| self.actor_spot(&a.id).is_some())
    }
    pub fn activate_possession(&mut self) -> bool {
        let Some(id) = self.possessed().map(|a| a.id.clone()) else {
            return false;
        };
        self.activate_possession_as(&id)
    }
    /// 按 actor 交付：把等待到达的人挪到当前位置，交给玩家。
    pub fn activate_possession_as(&mut self, id: &str) -> bool {
        if !self.possession_arrived_as(id) {
            return false;
        }
        let spot = self.actor_spot(id).expect("刚确认有位置");
        let a = self.actor_mut(id);
        a.locus = spot.locus();
        a.possession
            .as_mut()
            .expect("刚确认被附身")
            .awaiting_arrival = false;
        a.actions.bump_revision();
        true
    }
    pub fn release_possession(&mut self) -> Option<String> {
        let id = self.possessed()?.id.clone();
        self.release_possession_as(&id)
    }
    /// 按 actor 交还：释放这个人的附身，不影响其他被附身者；没被附身时返回 None。
    pub fn release_possession_as(&mut self, id: &str) -> Option<String> {
        self.actors.get(id)?.possession.as_ref()?;
        let a = self.actor_mut(id);
        a.possession = None;
        a.actions.bump_revision();
        // 交还的同行跟随者重新由世界带着走
        self.sync_walk_member(id);
        Some(id.to_owned())
    }
    /// 读档校验：玩家行为记录、附身状态、接续行走与自由位置。
    pub(crate) fn validate_player_actor(&self, a: &Actor) -> Result<()> {
        ensure!(
            a.player_events_valid(self.minutes),
            KernelError::snapshot("玩家行为来源记录无效")
        );
        if let Some(c) = &a.possession {
            ensure!(
                !a.is_avatar() && a.actions.agent_controlled && a.present(),
                KernelError::snapshot("附身目标身份无效")
            );
            ensure!(c.receipts_valid(), KernelError::snapshot("附身回执无效"));
            if let Some(owner) = &c.owner {
                check_owner(owner).map_err(|_| KernelError::snapshot("附身控制归属无效"))?;
            }
        }
        if let Some(walk) = &a.free_walk {
            // 接续行走是动作开始前的接近段，原动作挂在 pending 上。
            ensure!(
                a.current.pending.is_some(),
                KernelError::snapshot("接续行走进度无效")
            );
            walk.validate(&self.topo, self.walk_map.as_deref())?;
        }
        if matches!(a.locus.at, At::Free { .. }) {
            self.walk_map
                .as_ref()
                .ok_or_else(|| KernelError::snapshot("自由位置缺少行走地图"))?
                .check_free_locus(&a.locus, &self.topo)?;
        }
        Ok(())
    }
}

impl WorldSnapshot {
    /// host v6 及以前的 depart 会留下附身。只修它已经完成离场清理并记下离场事实的形状；
    /// 重复控制目标、错误身份、坏回执、未完成活动仍走原校验拒绝，不能靠丢弃控制字段掩盖坏档。
    /// 调用方须先装回历史，并在覆盖原档前备份；新版本和事务回滚不调用此兼容步骤。
    pub fn migrate_departed_possession(&mut self) -> bool {
        let controlled = self
            .actors
            .values()
            .filter(|a| a.possession.is_some() || (a.is_avatar() && a.present()))
            .count();
        if controlled != 1 {
            return false;
        }
        let Some(a) = self.actors.values_mut().find(|a| {
            !a.present()
                && !a.is_avatar()
                && a.avatar.is_none()
                && a.actions.agent_controlled
                && !a.needs.body.dead
                && a.possession.as_ref().is_some_and(Control::receipts_valid)
                && a.plan.is_empty()
                && a.free_walk.is_none()
                && a.current.is_idle()
                && a.current.action.is_none()
                && a.current.pending.is_none()
                && a.current.content.is_none()
                && a.current.locale == a.locus.locale
                && !a.actions.cancel_after_current
                && a.journal.events.iter().any(|event| {
                    event.at == a.current.started_at && event.text.starts_with("离开了：")
                })
        }) else {
            return false;
        };
        a.possession = None;
        true
    }
}
