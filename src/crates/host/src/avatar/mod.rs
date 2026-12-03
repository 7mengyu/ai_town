//! 化身与附身：按连接存放的控制租约、命令事务、方向输入、每拍的超时处理、发给控制者的状态。
//! 网络层不处理世界规则，世界规则在内核。
mod command;
mod input;
mod lease;
mod tick;
mod view;

use crate::{
    network::{self, Clients, NetworkEvent},
    runtime::Runtime,
};
use command::{AvatarFailure, AvatarRequest};
use kernel::KernelError;
use lease::Lease;
use protocol::{ClientMsg, PlayerView, ServerMsg};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    time::{Duration, Instant},
};

/// 每个世界一份：哪些连接各在控制谁。一个连接一次控制一位居民或化身；同一目标
/// 同时只能被一个连接控制（kernel 的附身互斥与这里的租约表共同保证）。不存档。
#[derive(Clone, Default)]
pub(crate) struct Controls {
    map: BTreeMap<u64, Control>,
}

/// 一个连接的控制：租约、目标、方向输入、交谈等待与回执账本。断线后保留恢复窗口，
/// 超时交还（见 tick.rs）。回执账本只在内存里：换租约就作废，重启后无人持有旧代次，
/// 重发的命令按新代次重新校验，不会误判。
#[derive(Clone)]
pub(crate) struct Control {
    lease: Lease,
    /// 控制目标：化身编号或被附身居民的编号。
    actor: String,
    /// 这一代控制的回执账本：同一序号重发按内容判幂等（见 command.rs 的 already_applied）。
    ledger: kernel::possession::Control,
    direction: [f64; 2],
    /// 最近的方向输入按住了奔跑键。
    run: bool,
    input_sequence: u64,
    input_at: Option<Instant>,
    /// 化身已经按方向输入走到了哪一刻：下一段从这里算起（见 tick.rs 的 advance_avatar）。
    moved_at: Option<Instant>,
    /// 轮到玩家发言的聊天、当时的动作版本与已等待的时长。
    turn: Option<(String, u64, Duration)>,
    last_tick: Option<Instant>,
}

impl Control {
    fn new(connection: u64, actor: &str) -> Self {
        let lease = Lease::grant(connection);
        let mut ledger = kernel::possession::Control::default();
        ledger.epoch = lease.epoch.clone();
        Self {
            lease,
            actor: actor.into(),
            ledger,
            direction: [0., 0.],
            run: false,
            input_sequence: 0,
            input_at: None,
            moved_at: None,
            turn: None,
            last_tick: None,
        }
    }
    fn halt(&mut self) {
        self.direction = [0., 0.];
    }
    /// 这一代控制的回执代次；与租约代次一致。
    fn ledger_epoch(&self) -> &str {
        &self.ledger.epoch
    }
    /// 这一代控制最近处理的操作编号。
    fn ledger_sequence(&self) -> u64 {
        self.ledger.last_sequence
    }
    /// 这一控制的回执账本：已处理过返回原回执，新编号为 None，过期编号报错。
    fn receipt(&self, epoch: &str, sequence: u64) -> Result<Option<Value>, KernelError> {
        self.ledger.receipt(epoch, sequence)
    }
    /// 记一条回执；超过上限时淘汰编号最小的。
    fn remember(&mut self, sequence: u64, receipt: Value) {
        self.ledger.last_sequence = sequence;
        self.ledger.receipts.insert(sequence, receipt);
        while self.ledger.receipts.len() > kernel::possession::RECEIPT_LIMIT {
            self.ledger.receipts.pop_first();
        }
    }
}

impl Controls {
    /// 有人在控制化身或附身的村民（含断线后的恢复窗口）。
    pub(crate) fn held(&self) -> bool {
        !self.map.is_empty()
    }
    pub(super) fn get(&self, connection: u64) -> Option<&Control> {
        self.map.get(&connection)
    }
    /// 这个连接当前控制的角色编号（居民编号或化身）；未控制时返回 None。
    /// 用于按连接裁剪名册 thought 的可见性。
    pub(crate) fn actor_of(&self, connection: u64) -> Option<&str> {
        self.map.get(&connection).map(|c| c.actor.as_str())
    }
    /// 角色操作要求本连接此刻持有在线租约。
    pub(crate) fn online_actor_of(&self, connection: u64) -> Option<&str> {
        self.get(connection)
            .filter(|c| c.lease.held_by(connection))
            .map(|c| c.actor.as_str())
    }
    /// 单机和受信内部读取不受控制租约限制；玩家只能读当前在线持有的居民。
    pub(crate) fn can_read_private(&self, player: Option<u64>, resident: &str) -> bool {
        player.is_none_or(|id| self.online_actor_of(id) == Some(resident))
    }
    pub(super) fn get_mut(&mut self, connection: u64) -> Option<&mut Control> {
        self.map.get_mut(&connection)
    }
    /// 目标被哪个连接控制（含恢复窗口）。
    pub(super) fn holder_of(&self, actor: &str) -> Option<u64> {
        self.map
            .values()
            .find(|c| c.actor == actor)
            .map(|c| c.lease.connection)
    }
    /// 恢复凭据对得上且还在恢复窗口里的条目，返回持有它的连接（可能是已断线的旧连接）。
    pub(super) fn find_resumable(&self, token: &str) -> Option<u64> {
        self.map
            .values()
            .find(|c| c.lease.resumable_with(token))
            .map(|c| c.lease.connection)
    }
    /// 在线控制：连接与目标。断线恢复窗口里的连接不发状态。
    pub(super) fn online(&self) -> Vec<(u64, String)> {
        self.map
            .values()
            .filter(|c| c.lease.online())
            .map(|c| (c.lease.connection, c.actor.clone()))
            .collect()
    }
    pub(super) fn insert(&mut self, connection: u64, control: Control) {
        self.map.insert(connection, control);
    }
    pub(super) fn remove(&mut self, connection: u64) {
        self.map.remove(&connection);
    }
    /// 全部持有控制的连接（含恢复窗口里的）。快照成 Vec，调用方随后可以改表。
    pub(super) fn keys(&self) -> Vec<u64> {
        self.map.keys().copied().collect()
    }
}

impl Runtime {
    pub(crate) fn network_command(&mut self, event: NetworkEvent, clients: &Clients) {
        match event {
            NetworkEvent::Disconnected(id) => {
                self.watchers.forget(id);
                self.connection_players.remove(&id);
                if let Some(control) = self.avatar_control.get_mut(id) {
                    control.lease.disconnect(Instant::now());
                    control.halt();
                    // 存盘失败由检查点自己记日志；断线本身不需要回执。
                    let _ = self.checkpoint(true);
                }
            }
            NetworkEvent::Command {
                connection,
                message,
                player,
                trusted,
            } => {
                if let Some(player) = player {
                    self.connection_players.entry(connection).or_insert(player);
                }
                match *message {
                    ClientMsg::Avatar {
                        world_id,
                        request_id,
                        epoch,
                        sequence,
                        command,
                    } => self.avatar_command(
                        connection,
                        AvatarRequest {
                            world_id,
                            request_id,
                            epoch,
                            sequence,
                            command,
                        },
                        clients,
                    ),
                    message @ ClientMsg::AvatarInput { .. } => {
                        self.avatar_input(connection, message, Instant::now())
                    }
                    other => self.command(connection, trusted, other, clients),
                }
            }
        }
    }

    pub(crate) fn players_view(&self) -> Vec<PlayerView> {
        let mut seen = BTreeSet::new();
        let mut players: Vec<_> = self
            .avatar_control
            .online()
            .into_iter()
            .filter_map(|(connection, actor)| {
                let player = self.connection_players.get(&connection)?;
                let actor = self.world.actor(&actor)?;
                if !actor.present() || !actor.player_controlled() || actor.needs.body.dead {
                    return None;
                }
                seen.insert(&player.id).then(|| PlayerView {
                    nickname: player.nickname.clone(),
                    character_name: actor.name.clone(),
                })
            })
            .collect();
        players.sort_by(|a, b| a.nickname.cmp(&b.nickname));
        players
    }

    /// 命令或输入带的控制代次必须是这个连接当前在线的租约。
    fn check_control(&self, connection: u64, epoch: &str) -> Result<(), AvatarFailure> {
        if self
            .avatar_control
            .get(connection)
            .is_some_and(|c| c.lease.admits(connection, epoch))
        {
            Ok(())
        } else {
            Err(AvatarFailure::ControlLost("你离开了一会儿，已自动退出控制"))
        }
    }

    /// 授予新租约：输入、位置上报与交谈等待都清掉，回执账本换新代次。一个连接已有
    /// 控制时（换目标或接回）先交回旧条目，同一连接一次只控制一位。
    fn grant_control(&mut self, connection: u64, actor: &str) {
        self.avatar_control
            .insert(connection, Control::new(connection, actor));
    }

    /// 每拍给每个在线的控制者发一次各自的状态；世界已让目标离场时，撤销该连接的
    /// 租约并补发最后一次退出状态。别的连接的控制不受影响。
    pub(crate) fn avatar_publish(&mut self, clients: &Clients) {
        for (connection, actor) in self.avatar_control.online() {
            let gone = !self
                .world
                .actor(&actor)
                .is_some_and(|a| a.present() && a.player_controlled());
            if gone {
                // depart 在本拍的世界推进或动作结算里已清掉附身；租约和方向输入不落盘，直接作废。
                // 必须保留原连接来发这一次消息，不能清完租约后让页面永远等不到 controlled=false。
                self.avatar_control.remove(connection);
            }
            network::send_to(
                clients,
                connection,
                &ServerMsg::AvatarState {
                    state: self.avatar_session(connection),
                },
            );
        }
    }
}
