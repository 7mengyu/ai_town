# 构建上下文是仓库的 src/ 目录：
#   docker build -f docs/deploy/Dockerfile -t ai-town:0.6.0 src

ARG NODE_IMAGE=node:22-bookworm-slim
ARG RUST_IMAGE=rust:1.88-bookworm
ARG RUNTIME_IMAGE=debian:bookworm-slim

# 前端与官方安装包布局（web 页面 + app 数据）
FROM ${NODE_IMAGE} AS web
WORKDIR /build
COPY package.json pnpm-lock.yaml pnpm-workspace.yaml ./
COPY frontend/town-2d/package.json frontend/town-2d/
COPY frontend/town-shared/package.json frontend/town-shared/
RUN corepack enable && corepack pnpm install --frozen-lockfile
COPY . .
RUN corepack pnpm build
# 复用 scripts/app-bundle.mjs，保证数据、许可和页面布局与安装包一致
RUN node -e "import('./scripts/app-bundle.mjs').then((m) => console.log(m.stageAppBundle('/bundle').length + ' files'))"

# Rust 管理服务与世界进程
FROM ${RUST_IMAGE} AS rust
WORKDIR /build
# 直连 crates.io 会超时，构建时改用 rsproxy 镜像
ENV CARGO_HOME=/usr/local/cargo
RUN printf '%s\n' \
  '[source.crates-io]' \
  'replace-with = "rsproxy-sparse"' \
  '[source.rsproxy-sparse]' \
  'registry = "sparse+https://rsproxy.cn/index/"' \
  > /usr/local/cargo/config.toml
COPY Cargo.toml Cargo.lock ./
COPY crates crates
RUN cargo build --locked --release -p host -p manager --bins

# 运行镜像：只放二进制、页面和自带数据，用户数据挂到 /data
# 不装系统 CA：ureq 使用编译进二进制的 webpki-roots
FROM ${RUNTIME_IMAGE}
WORKDIR /app
COPY --from=rust /build/target/release/host /app/bin/host
COPY --from=rust /build/target/release/town-manager /app/bin/town-manager
COPY --from=web /bundle/app /app/app
COPY --from=web /bundle/web /app/web

# 默认监听所有接口；对外访问的 Host 由 TOWN_ALLOWED_HOSTS 决定
ENV TOWN_BIND=0.0.0.0
EXPOSE 5174
VOLUME ["/data"]

CMD ["/app/bin/town-manager", "--root", "/data", "--app", "/app/app", "--web", "/app/web", "--host-bin", "/app/bin/host", "--port", "5174"]