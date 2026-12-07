# 阿里云 ECS 容器化部署

把 `my_town` 的 Rust 管理服务（`town-manager`）和前端打进一个镜像，部署到阿里云 ECS，公网入口由宿主机上的 Nginx 负责。适用 Linux x86_64（ARM 也可，直接在对应架构的机器上构建）。

## 先看这里

`src/docs/README.md` 的安全说明写明：当前只完成了可信局域网验收，**公网部署前必须另行完成安全加固与评估**。页面、登录和世界连接都是明文 HTTP/WebSocket，登录 Cookie 没有 `Secure` 标记。

因此本方案只建议小范围使用，并且必须用安全组限制来源 IP（只放行 63000）。更安全的做法是通过 Tailscale、ZeroTier 或云内网访问，不直接开放公网。

## 进程与端口

公网只开放 Nginx 的 `63000` 一个端口，页面、HTTP API 和世界 WebSocket 都走它：

```text
浏览器 -> Nginx(63000) -> town-manager(127.0.0.1:5174) -> 世界进程(127.0.0.1:随机端口)
```

镜像里常驻一个 `town-manager`，用 host 网络跑在宿主机上：

- `63000/tcp`（Nginx）：公网唯一入口。普通请求和 `/world/` 的 WebSocket 升级都转发到 `127.0.0.1:5174`。
- `5174/tcp`（town-manager）：页面、HTTP API、登录，并在本机代理 `/world/` 的世界 WebSocket。安全组不放行这个端口，公网不可直达，只有 Nginx 访问它。
- 世界进程端口：每开一个"小镇"，`town-manager` 会启动一个 `host` 进程，监听 `127.0.0.1` 上的**随机 TCP 端口**（`--port 0`），由 manager 在本机代理连接（Compose 里 `TOWN_WORLD_BIND=127.0.0.1`）。公网不需要也不应该放行这段端口。
- 出方向 `443/tcp`：调用在线模型 API、下载内置模型需要。

打开小镇时，`town-manager` 返回给浏览器的世界地址是同源相对路径 `/world/<小镇ID>?player=<token>`，前端拼成当前站点的 WebSocket 地址，例如 `http://<公网IP>:63000` 对应 `ws://<公网IP>:63000/world/...`。manager 校验后只连接内部运行表里的世界端口，world 进程的签名、过期和成员校验保持不变。

### 可选：收窄世界进程的本机端口范围

世界进程监听的随机端口来自 Linux 的临时端口范围，可先查看：

```sh
cat /proc/sys/net/ipv4/ip_local_port_range
```

默认通常是 `32768 60999`。世界进程只监听 `127.0.0.1`，公网不可达，这个范围**只影响本机内部端口分配**，与安全组放行无关。如果想让世界进程集中使用某段端口（便于 `ss -ltnp` 排查、不与本机其他服务混在一起），可以收窄：

```sh
cat >/etc/sysctl.d/99-ai-town.conf <<'EOF'
net.ipv4.ip_local_port_range = 40000 41999
EOF
sysctl --system
cat /proc/sys/net/ipv4/ip_local_port_range
```

范围不要小于约 1000：它同时供世界进程监听和调用模型时的出站连接使用。改完后要重启容器，新启动的世界进程才会用新范围。

## 开通端口

### 1. 阿里云安全组（入方向）

只放行 Nginx 的 63000（来源填实际访问者的公网 IP，最安全）：

| 协议 | 端口范围 | 来源 |
| --- | --- | --- |
| TCP | `63000` | 你的公网 IP/32 |

`5174` 和世界进程端口（`40000-41999` 或系统临时端口范围）都只在服务器本机使用，**不要放行**；旧部署里放行世界端口范围的规则应删除。

多人从不同网络访问时来源只能放宽，风险随之上升。不要放行其他端口。

### 2. 系统防火墙

Ubuntu（ufw）：

```sh
ufw allow 63000/tcp
ufw status
```

CentOS / Alibaba Cloud Linux（firewalld）：

```sh
firewall-cmd --permanent --add-port=63000/tcp
firewall-cmd --reload
firewall-cmd --list-ports
```

如果系统没有启用防火墙，安全组就是唯一防线。

## 构建镜像

在仓库根目录（`my_town/`，`src/` 的上一级）执行：

```sh
docker build -f docs/deploy/Dockerfile -t ai-town:0.6.0 src
```

说明：

- 构建上下文是 `src/`，`src/.dockerignore` 已排除 `target/`、`node_modules/`、前端旧产物和 `config/credentials.json`。
- 第一次构建要下载 Node、Rust 镜像并编译整个工作区，时间较长，建议 ECS 至少 4 GB 内存（不足时加 swap，或在本地构建后推送到阿里云 ACR 再拉取）。
- 镜像里不包含 `llama-server` 和内置模型文件，所以设定里不会出现"内置模型"；使用在线模型即可。

## 首次部署

推荐用 Compose。仓库里的文件在 `docs/deploy/`，复制到 ECS 的部署目录后执行：

```sh
mkdir -p /data/ai-town/data
cd docs/deploy          # ECS 上换成实际部署目录
cp .env.example .env
# 编辑 .env：TOWN_ALLOWED_HOSTS 填实际访问地址（IP:63000），TOWN_ADMIN_PASSWORD 换强口令
docker compose up -d
docker compose logs -f --tail 50
```

公网流量由宿主机上的 Nginx 负责（63000 转发到 `127.0.0.1:5174`）。安装 Nginx 并启用仓库里的配置：

```sh
apt-get install -y nginx     # CentOS / Alibaba Cloud Linux 用 dnf install -y nginx
cp nginx/ai-town.conf /etc/nginx/conf.d/ai-town.conf
nginx -t
systemctl enable --now nginx
systemctl reload nginx
```

Compose 使用 host 网络，数据目录固定为 `/data/ai-town/data`，等价于下面的 `docker run`。

不用 Compose 时：

```sh
docker run -d --name ai-town \
  --init \
  --network host \
  --restart unless-stopped \
  --stop-timeout 60 \
  -e TOWN_BIND=0.0.0.0 \
  -e TOWN_ALLOWED_HOSTS='203.0.113.10:63000' \
  -e TOWN_ADMIN_USER=admin \
  -e TOWN_ADMIN_PASSWORD='替换成强口令' \
  -e TOWN_TRUSTED_PROXY=1 \
  -e TOWN_WORLD_BIND=127.0.0.1 \
  -v /data/ai-town/data:/data \
  ai-town:0.6.0
```

参数说明：

- `--network host` / `network_mode: host`：世界进程端口是随机分配的，用 host 网络最可靠。host 网络仅支持 Linux。
- `TOWN_ALLOWED_HOSTS`：填浏览器地址栏里实际使用的 `<公网IP或域名>:63000`，多个用逗号分隔。不填会因 Host 校验被拒绝。不要随便写 `*`。
- `TOWN_TRUSTED_PROXY=1`：Nginx 会传 `X-Real-IP`，设置后登录失败按真实客户端 IP 统计。Compose 文件已默认设置；没有可信反向代理时必须去掉。
- `TOWN_WORLD_BIND=127.0.0.1`：世界进程只监听回环，公网只能经 manager 的 `/world/` 代理访问。Compose 文件已默认设置。
- `TOWN_ADMIN_USER` / `TOWN_ADMIN_PASSWORD`：每次启动都会同步管理员，后台改过的口令会被这里覆盖。
- `-v /data/ai-town/data:/data`：账号、存档、录像、日志和模型密钥都在这里，必须挂载。
- `--stop-timeout 60` / `stop_grace_period: 60s`：给各世界保存存档留时间，默认 10 秒可能不够。

## 验证

在 ECS 上：

```sh
curl -s http://127.0.0.1:5174/api/towns/health
curl -s http://127.0.0.1:63000/api/towns/health
ss -ltnp | grep -E ':63000|:5174'
docker logs --tail 50 ai-town
```

两个健康接口都应返回包含 `town-manager` 的 JSON；63000 上是 Nginx、5174 上是 town-manager。然后浏览器打开：

```text
http://<公网IP>:63000
```

未登录访问 `/`、`/index.html`、`/game.html` 会重定向到 `/login.html`。首次用管理员账号登录，在管理后台生成注册码，再把地址和注册码发给玩家。

打开小镇后，浏览器 DevTools 的 Network 里世界 WebSocket 地址应是 `ws://<公网IP>:63000/world/<小镇ID>?player=...`；`ss -ltnp` 应只看到世界进程监听 `127.0.0.1:<端口>`。

## 日常操作

```sh
cd docs/deploy   # ECS 上的部署目录

# 日志
docker compose logs -f --tail 100
tail -f /data/ai-town/data/towns/<小镇ID>/host.log

# 停止（等待世界保存）
docker compose stop

# 启动
docker compose start

# 改了 .env 或换了同名镜像后重建容器
docker compose up -d --force-recreate

# 删除容器（/data/ai-town/data 保留）
docker compose down
```

Compose 文件顶层固定了 `name: ai-town`，不会把同机其他 Compose 项目当成 orphan 删除。

更新版本：

```sh
docker build -f docs/deploy/Dockerfile -t ai-town:0.6.1 src
# 把 docker-compose.yml 里的 image 改成 ai-town:0.6.1
docker compose up -d
```

## 数据与备份

`/data/ai-town/data/` 下主要有：

- `users.json`、`register-codes.json`：账号与注册码
- `resident-library/`：所有小镇共用的自定义村民模板
- `towns/<小镇ID>/`：`world.json`、`history/`、`recordings/`、`logs/`、`host.log` 等
- `config/`：`application.json`、`providers.json`、`credentials.json`（模型密钥）、`preferences.json`
- `builtin-model/`：内置模型（使用在线模型时为空）

备份前先停容器，避免复制到写了一半的存档：

```sh
docker compose stop
tar czf /data/ai-town-data-$(date +%F).tar.gz -C /data/ai-town data
docker compose start
```

恢复时把 `data` 解压回 `/data/ai-town/` 再启动。

## 排错

| 现象 | 检查 |
| --- | --- |
| 页面打不开 | 安全组和系统防火墙是否放行 63000；`ss -ltnp \| grep 63000`（Nginx）和 `grep 5174`（manager）；`docker compose logs` |
| 登录后接口 403 | `TOWN_ALLOWED_HOSTS` 没写实际访问的 `IP:63000` |
| 能进登录页，进小镇一直连接中 | Nginx 是否有 `/world/` 的 location 且带 `Upgrade`/`Connection "upgrade"` 头（`nginx -T \| grep -A3 'location /world/'`）；manager 日志里 `/world/` 代理的报错；`TOWN_WORLD_BIND` 是否为 `127.0.0.1`；`ss -ltnp \| grep 127.0.0.1` 看世界进程是否在监听 |
| 世界启动失败 | `/data/ai-town/data/towns/<小镇ID>/host.log` |
| 模型调用失败 | ECS 出站 443 是否可用；管理员在"设定"里配置的模型地址和密钥是否正确 |
| 5174 被占用 | `town-manager` 会顺延到 5175 等端口，但 Nginx 固定代理 5174；先释放端口再启动 |

## 安全边界

- 明文 HTTP：当前仍是明文 HTTP，口令、会话 Cookie 和世界连接都可能被中间人看到。只给可信的人用，并用安全组限定来源 IP。
- HTTPS：当前没有配置证书。以后在 Nginx 上加 TLS 时，页面和 `/world/` 同源，世界连接会跟着走 `wss`，不再受浏览器混合内容限制；需要自备证书并改 Nginx 监听，属于后续工作。
- 同一 IP 连续登录失败 5 次会锁定 99 天，共享出口 IP 的玩家会互相影响；管理员可在后台"登录锁定"解锁。当前部署经 Nginx 访问，`X-Real-IP` 加 `TOWN_TRUSTED_PROXY=1` 按真实客户端 IP 统计；没有可信反向代理时不要开这个开关。
- 世界进程只监听 `127.0.0.1`，公网无法直达；`/world/` 代理只连接内部运行表里的世界端口，不会成为任意端口转发器。
- 管理员口令务必用强口令，并注意环境变量会覆盖后台修改的口令。
