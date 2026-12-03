//! 化身命令：检查世界与控制代次、按操作编号去重，改动世界后存盘，失败整体回滚；回执带失败类别。
//! 成功时回执的说明一般为空；神力把给玩家看的结果写在这里，页面当提示显示。
use crate::{
    network::{self, Clients},
    runtime::Runtime,
    transaction::Abort,
};
use agent::AgentError;
use kernel::KernelError;
use protocol::{Appearance, AvatarCommand as Command, AvatarResultCode, ServerMsg};
use serde_json::{json, Value};
use std::fmt;

/// 一条化身命令连同它所属的世界、控制代次与操作编号。
pub(crate) struct AvatarRequest {
    pub world_id: String,
    pub request_id: String,
    pub epoch: String,
    pub sequence: u64,
    pub command: Command,
}

/// 化身命令失败的原因；决定回执里的类别与说明。
pub(super) enum AvatarFailure {
    WrongWorld,
    NotReady,
    /// 租约失效、恢复窗口已过或恢复凭据不对。
    ControlLost(&'static str),
    /// 同一操作编号已用于其他内容。
    SequenceConflict,
    /// 上一次存盘失败还没恢复。
    SaveNotRecovered,
    Paused,
    /// 附身的村民还没走到。
    Busy(&'static str),
    /// 另一个页面正在控制。
    Occupied(String),
    /// 内核规则不允许。
    World(KernelError),
    /// 村民会话交接失败。
    Agent(AgentError),
    Rejected(String),
}

impl AvatarFailure {
    fn code(&self) -> AvatarResultCode {
        match self {
            Self::WrongWorld => AvatarResultCode::WrongWorld,
            Self::NotReady => AvatarResultCode::NotReady,
            Self::ControlLost(_) => AvatarResultCode::ControlLost,
            Self::SequenceConflict => AvatarResultCode::Conflict,
            Self::SaveNotRecovered => AvatarResultCode::SaveFailed,
            Self::Paused => AvatarResultCode::Paused,
            Self::Busy(_) => AvatarResultCode::Busy,
            Self::Occupied(_) => AvatarResultCode::Occupied,
            Self::World(_) => AvatarResultCode::World,
            Self::Agent(_) | Self::Rejected(_) => AvatarResultCode::Rejected,
        }
    }
}

impl fmt::Display for AvatarFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WrongWorld => f.write_str("世界已变化，请重新进入"),
            Self::NotReady => f.write_str("请先设置世界观"),
            Self::SequenceConflict => f.write_str("操作编号已用于其他内容"),
            Self::SaveNotRecovered => f.write_str("保存尚未恢复，请稍后重试"),
            Self::Paused => f.write_str("世界已暂停，请先继续运行"),
            Self::ControlLost(message) | Self::Busy(message) => f.write_str(message),
            Self::Occupied(message) | Self::Rejected(message) => f.write_str(message),
            Self::World(error) => write!(f, "{error}"),
            Self::Agent(error) => write!(f, "{error}"),
        }
    }
}

impl From<KernelError> for AvatarFailure {
    fn from(error: KernelError) -> Self {
        Self::World(error)
    }
}

impl From<AgentError> for AvatarFailure {
    fn from(error: AgentError) -> Self {
        Self::Agent(error)
    }
}

/// 回执里的失败：类别与说明。
struct Rejection {
    code: AvatarResultCode,
    message: String,
}

impl From<AvatarFailure> for Rejection {
    fn from(failure: AvatarFailure) -> Self {
        Self {
            code: failure.code(),
            message: failure.to_string(),
        }
    }
}

/// 命令内容本身，用来比对同号重发、记回执账本和玩家行为记录。
fn fingerprint(command: &Command) -> Value {
    serde_json::to_value(command).expect("化身命令可以序列化")
}

impl Runtime {
    pub(super) fn avatar_command(
        &mut self,
        connection: u64,
        request: AvatarRequest,
        clients: &Clients,
    ) {
        // 回执原样带回请求编号；超长的编号不回显，整条命令丢弃。
        if request.request_id.len() > kernel::ID_MAX_BYTES {
            return;
        }
        let (ok, code, message) = match self.run_avatar_command(connection, &request) {
            Ok(note) => (true, AvatarResultCode::Ok, note),
            Err(rejection) => (false, rejection.code, rejection.message),
        };
        let quiet = matches!(request.command, Command::View | Command::Heartbeat);
        network::send_to(
            clients,
            connection,
            &ServerMsg::AvatarResult {
                request_id: request.request_id,
                ok,
                code,
                message,
                state: self.avatar_session(connection),
            },
        );
        if ok && !quiet {
            network::broadcast_roster(clients, &self.avatar_control, &self.roster());
        }
    }

    /// 世界、就绪、控制代次与去重检查都过了，才进事务。成功时返回给玩家看的说明（多数为空）。
    fn run_avatar_command(
        &mut self,
        connection: u64,
        request: &AvatarRequest,
    ) -> Result<String, Rejection> {
        let AvatarRequest {
            world_id,
            epoch,
            sequence,
            command,
            ..
        } = request;
        if *world_id != self.population.world_id {
            return Err(AvatarFailure::WrongWorld.into());
        }
        match command {
            Command::View => return Ok(String::new()),
            Command::Heartbeat => {
                self.check_control(connection, epoch)?;
                if let Some(control) = self.avatar_control.get_mut(connection) {
                    control.lease.beat();
                }
                return Ok(String::new());
            }
            _ => {}
        }
        if !self.world_settings.ready() {
            return Err(AvatarFailure::NotReady.into());
        }
        let lifecycle = matches!(
            command,
            Command::Enter { .. } | Command::Possess { .. } | Command::Resume { .. }
        );
        if !lifecycle {
            self.check_control(connection, epoch)?;
            if self.already_applied(connection, epoch, *sequence, command)? {
                return Ok(String::new());
            }
        }
        if self.save_failed {
            return Err(AvatarFailure::SaveNotRecovered.into());
        }
        self.commit_avatar_command(connection, *sequence, command, lifecycle)
    }

    /// 同一代次同一序号的命令已经执行过：内容一样算重发成功，不一样拒绝。
    fn already_applied(
        &self,
        connection: u64,
        epoch: &str,
        sequence: u64,
        command: &Command,
    ) -> Result<bool, AvatarFailure> {
        let control = self
            .avatar_control
            .get(connection)
            .ok_or_else(|| AvatarFailure::Rejected("没有玩家控制目标".into()))?;
        match control.receipt(epoch, sequence)? {
            None => Ok(false),
            Some(old) if old == fingerprint(command) => Ok(true),
            Some(_) => Err(AvatarFailure::SequenceConflict),
        }
    }

    /// 改动、记回执与玩家行为、存盘是一个事务；失败时整体回滚，存盘失败时世界停下等保存恢复。
    fn commit_avatar_command(
        &mut self,
        connection: u64,
        sequence: u64,
        command: &Command,
        lifecycle: bool,
    ) -> Result<String, Rejection> {
        let actor_before = self.avatar_control.get(connection).map(|c| c.actor.clone());
        let outcome = self.transact(|rt| {
            let note = rt.apply_avatar_command(connection, command)?;
            // 交还之后控制条目已撤销，不能把这条命令记进别人的回执账本。
            let leave = matches!(command, Command::Leave);
            if !lifecycle && !leave {
                rt.avatar_control
                    .get_mut(connection)
                    .expect("非生命周期的命令必然有控制")
                    .remember(sequence, fingerprint(command));
            }
            let actor = if leave {
                actor_before
                    .clone()
                    .unwrap_or_else(|| rt.world.player_id().to_owned())
            } else {
                rt.avatar_control
                    .get(connection)
                    .map(|c| c.actor.clone())
                    .unwrap_or_else(|| rt.world.player_id().to_owned())
            };
            let event = match command {
                Command::Resume { .. } => json!({"kind":"resume"}),
                _ => fingerprint(command),
            };
            rt.world.record_player_event(&actor, event);
            Ok::<_, AvatarFailure>(note)
        });
        let aborted = match outcome {
            Ok(note) => return Ok(note),
            Err(aborted) => aborted,
        };
        if let Some(control) = self.avatar_control.get_mut(connection) {
            control.halt();
        }
        let message = aborted.to_string();
        let code = match &aborted.cause {
            Abort::SaveFailed(_) => {
                self.speed = 0.;
                AvatarResultCode::SaveFailed
            }
            Abort::Rejected(failure) => failure.code(),
        };
        Err(Rejection { code, message })
    }

    /// 执行一条化身命令；成功时返回给玩家看的说明，只有神力写，其他为空。
    fn apply_avatar_command(
        &mut self,
        connection: u64,
        command: &Command,
    ) -> Result<String, AvatarFailure> {
        match command {
            Command::Enter { name, appearance } => self.enter(connection, name, appearance),
            Command::Possess { resident } => self.take_over(connection, resident),
            Command::Resume { token } => self.resume_control(connection, token),
            Command::Leave => self.release_player(connection),
            Command::Profile { name, appearance } => {
                Ok(self.world.avatar_profile(name, appearance.clone())?)
            }
            Command::Stop => {
                if self.awaiting_arrival(connection) {
                    return Err(AvatarFailure::Busy("等待到达期间请使用交还 AI 取消接管"));
                }
                self.stop_own_action(connection);
                if let Some(control) = self.avatar_control.get_mut(connection) {
                    control.halt();
                }
                Ok(())
            }
            Command::View | Command::Heartbeat => Ok(()),
            Command::Portal { .. }
            | Command::Action { .. }
            | Command::Interact { .. }
            | Command::RequestTurn { .. }
            | Command::Miracle { .. } => return self.act(connection, command),
        }
        .map(|()| String::new())
    }

    /// 停下自己控制的目标正在做的事。多人联机里每个玩家只停自己控制的人。
    fn stop_own_action(&mut self, connection: u64) {
        if let Some(actor) = self.avatar_control.get(connection).map(|c| c.actor.clone()) {
            self.world.avatar_stop_as(&actor);
        }
    }

    /// 在世界里做事：穿门、动作、互动、请求发言、施展神力。附身的村民还没走到或世界暂停时不行。
    /// 成功时返回给玩家看的说明（神力的结果），其他为空。
    fn act(&mut self, connection: u64, command: &Command) -> Result<String, AvatarFailure> {
        if self.awaiting_arrival(connection) {
            return Err(AvatarFailure::Busy("等待村民到达后才能操作，可随时交还 AI"));
        }
        if self.speed <= 0. {
            return Err(AvatarFailure::Paused);
        }
        if let Some(control) = self.avatar_control.get_mut(connection) {
            control.halt();
        }
        let actor = self
            .avatar_control
            .get(connection)
            .map(|c| c.actor.clone())
            .ok_or_else(|| AvatarFailure::Rejected("没有玩家控制目标".into()))?;
        match command {
            Command::Portal { id } => self.world.avatar_portal_as(&actor, id)?,
            Command::Action { revision, action } => {
                let id = self.next_action_id(connection);
                self.world
                    .avatar_action_as(&actor, &id, *revision, action)?;
            }
            Command::Interact { revision, command } => {
                let id = self.next_action_id(connection);
                self.world
                    .avatar_interact_as(&actor, &id, *revision, command)?;
            }
            Command::RequestTurn { chat_id, revision } => self
                .world
                .avatar_request_turn_as(&actor, chat_id, *revision)?,
            Command::Miracle {
                revision,
                recipient,
                miracle,
            } => return Ok(self.world.avatar_miracle(*revision, recipient, *miracle)?),
            Command::View
            | Command::Heartbeat
            | Command::Enter { .. }
            | Command::Possess { .. }
            | Command::Resume { .. }
            | Command::Leave
            | Command::Profile { .. }
            | Command::Stop => return Err(AvatarFailure::Rejected("化身命令分派出错".into())),
        }
        Ok(String::new())
    }

    /// 这个连接控制的附身目标是否还在等走到。化身与等待中的接管为 false 之外的目标不受限。
    fn awaiting_arrival(&self, connection: u64) -> bool {
        self.avatar_control
            .get(connection)
            .and_then(|c| self.world.possession_of(&c.actor))
            .is_some_and(|p| p.awaiting_arrival)
    }

    /// 进入化身。同一页面重复进入算成功；别的页面在控制（化身或任何居民）时拒绝。
    fn enter(
        &mut self,
        connection: u64,
        name: &str,
        appearance: &Appearance,
    ) -> Result<(), AvatarFailure> {
        if self.connection_players.contains_key(&connection) {
            return Err(AvatarFailure::Rejected("请在角色页选择居民进入小镇".into()));
        }
        if let Some(holder) = self.avatar_control.holder_of(kernel::avatar::ID) {
            return if holder == connection {
                Ok(())
            } else {
                Err(AvatarFailure::Occupied("化身正在另一页面使用".into()))
            };
        }
        self.world.avatar_enter(name, appearance.clone())?;
        self.grant_control(connection, kernel::avatar::ID);
        Ok(())
    }

    /// 附身村民：内核接管并记下控制归属，村民会话清掉在途请求与等待。同一页面对同一
    /// 村民重复附身算成功；目标被别的页面控制时明确报占用；一个页面想换目标先交还。
    fn take_over(&mut self, connection: u64, resident: &str) -> Result<(), AvatarFailure> {
        if let Some(holder) = self.avatar_control.holder_of(resident) {
            return if holder == connection {
                Ok(())
            } else {
                let controller = self.connection_players.get(&holder).filter(|_| {
                    self.avatar_control
                        .get(holder)
                        .is_some_and(|control| control.lease.online())
                });
                let message = controller.map_or_else(
                    || "该村民正被另一个页面控制".into(),
                    |player| format!("该村民正由 {} 控制", player.nickname),
                );
                Err(AvatarFailure::Occupied(message))
            };
        }
        if self.avatar_control.get(connection).is_some() {
            return Err(AvatarFailure::Occupied(
                "请先交还当前控制目标；一个页面一次只控制一位".into(),
            ));
        }
        let owner = self
            .connection_players
            .get(&connection)
            .map(|player| player.id.clone())
            .unwrap_or_else(|| format!("c{connection}"));
        // 一个玩家身份同时只能控制一位居民：另一个页面（包括断线恢复窗口里的）已经
        // 控制着同一玩家的角色时不再放行；不自动交还那一页，由玩家自己决定。
        for control in self.avatar_control.map.values() {
            if control.lease.connection == connection || control.actor == resident {
                continue;
            }
            if self.world.controller_of(&control.actor) == Some(owner.as_str()) {
                return Err(AvatarFailure::Occupied(
                    "你已在另一个页面控制着一位角色，请先交还或等待重连窗口结束".into(),
                ));
            }
        }
        self.world.possess_by(resident, &owner)?;
        self.driver
            .runtime
            .player_handover(&mut self.world, resident)?;
        self.grant_control(connection, resident);
        Ok(())
    }

    /// 断线后凭恢复凭据接回控制：找到凭据对得上的旧条目，换到新连接与新的控制代次。
    fn resume_control(&mut self, connection: u64, token: &str) -> Result<(), AvatarFailure> {
        let holder = self
            .avatar_control
            .find_resumable(token)
            .ok_or(AvatarFailure::ControlLost("恢复窗口已结束，请重新进入"))?;
        let actor = self
            .avatar_control
            .get(holder)
            .map(|c| c.actor.clone())
            .expect("刚找到的条目");
        if !self
            .world
            .actor(&actor)
            .is_some_and(|a| a.player_controlled())
        {
            return Err(AvatarFailure::ControlLost(
                "控制目标已交还给 AI，请重新附身",
            ));
        }
        // 恢复凭据只在原玩家手里有意义：别的玩家拿着它也接不回控制。
        if let (Some(player), Some(owner)) = (
            self.connection_players.get(&connection),
            self.world.controller_of(&actor),
        ) {
            if owner != player.id {
                return Err(AvatarFailure::ControlLost("控制已丢失，请重新附身"));
            }
        }
        self.avatar_control.remove(holder);
        self.grant_control(connection, &actor);
        Ok(())
    }

    /// 交还控制：附身的村民还给 AI，化身离场；只撤这个连接的租约，别的连接不受影响。
    fn release_player(&mut self, connection: u64) -> Result<(), AvatarFailure> {
        let actor = self.avatar_control.get(connection).map(|c| c.actor.clone());
        match actor.as_deref() {
            Some(kernel::avatar::ID) => {
                self.world.avatar_leave()?;
            }
            Some(resident) => {
                if let Some(id) = self.world.release_possession_as(resident) {
                    self.world
                        .record_player_event(&id, json!({"kind":"release"}));
                    self.driver.runtime.player_handover(&mut self.world, &id)?;
                }
            }
            None => {
                self.world.avatar_leave()?;
            }
        }
        self.avatar_control.remove(connection);
        Ok(())
    }

    /// 断线超时或控制目标死亡时交还控制；失败时状态已恢复，下一拍再试。
    pub(super) fn release_player_safely(&mut self, connection: u64) {
        if let Err(aborted) = self.transact(|rt| rt.release_player(connection)) {
            if let Some(control) = self.avatar_control.get_mut(connection) {
                control.halt();
            }
            // 存盘失败已由检查点记日志，这里只记其他原因，不每拍刷屏。
            if let Abort::Rejected(error) = &aborted.cause {
                eprintln!("[host] 交还控制失败：{error}");
            }
        }
    }

    fn next_action_id(&self, connection: u64) -> String {
        let control = self.avatar_control.get(connection).expect("已验证控制者");
        format!(
            "control/{}/{}",
            control.ledger_epoch(),
            control.ledger_sequence() + 1
        )
    }
}
