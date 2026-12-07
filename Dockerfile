# ==============================================================================
# 多阶段生产镜像构建（cargo-chef 依赖缓存分层 + debian-slim 最小运行时）
# ==============================================================================

# 阶段 1：准备带 cargo-chef 与 lld 链接器的构建基础镜像
FROM lukemathwalker/cargo-chef:latest-rust-1-bookworm AS chef
WORKDIR /app
RUN apt-get update && apt-get install -y --no-install-recommends lld clang \
    && rm -rf /var/lib/apt/lists/*

# 阶段 2：仅分析 Cargo.toml / Cargo.lock，生成依赖配方 recipe.json
FROM chef AS planner
COPY . .
RUN cargo chef prepare --recipe-path recipe.json

# 阶段 3：先只编译第三方依赖（只要 Cargo.lock 不变，Docker 就会直接命中这一层缓存）
FROM chef AS builder
COPY --from=planner /app/recipe.json recipe.json
# 预编译依赖前先固定工具链，避免 cook 与最终 build 使用不同 Rust 版本导致依赖全量重编
COPY --from=planner /app/rust-toolchain.toml rust-toolchain.toml
RUN cargo chef cook --release --recipe-path recipe.json

# 再拷入业务源码并开启 SQLX_OFFLINE=true，离线完成编译期 SQL 校验与 release 编译
COPY . .
ENV SQLX_OFFLINE=true
RUN cargo build --release --bin zero2prod

# 阶段 4：精简运行时镜像（不包含 Rust 工具链与源码，体积从数 GB 压到 ~100MB）
FROM debian:bookworm-slim AS runtime
WORKDIR /app
RUN apt-get update -y \
    && apt-get install -y --no-install-recommends openssl ca-certificates \
    && apt-get autoremove -y \
    && apt-get clean -y \
    && rm -rf /var/lib/apt/lists/*
COPY --from=builder /app/target/release/zero2prod zero2prod
COPY configuration configuration
ENV APP_ENVIRONMENT=production
ENTRYPOINT ["./zero2prod"]
