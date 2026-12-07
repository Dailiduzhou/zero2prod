# 本地开发环境搭建与排坑指南（中国大陆高校适用）

本指南面向 Windows（WSL2）、macOS（Apple Silicon / Intel）与 Linux 环境的同学，目标是在 **10 分钟内** 让本仓库开箱可编、可测、可看文档。

---

## 1. 安装 Rust 工具链（`rustup`）

> **Windows 同学强烈建议**：结合 Linux 环境配置内容，优先在 **WSL2 (Ubuntu)** 内安装和开发 Rust，可以避免大量 Windows 路径、Shell 脚本和底层依赖坑。

### 方式 A：官方安装（需稳定网络环境）

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

### 方式 B：国内镜像加速安装（推荐，使用字节跳动 `rsproxy.cn`）

```bash
export RUSTUP_DIST_SERVER="https://rsproxy.cn"
export RUSTUP_UPDATE_ROOT="https://rsproxy.cn/rustup"
curl --proto '=https' --tlsv1.2 -sSf https://rsproxy.cn/rustup-init.sh | sh
```

安装完成后重新打开终端（或执行 `source "$HOME/.cargo/env"`），验证版本：

```bash
rustc --version
cargo --version
rustup component add rustfmt clippy
```

---

## 2. 配置 Cargo 国内镜像源（解决 `cargo build` 下载依赖超时）

编辑（或新建）用户全局配置文件 `~/.cargo/config.toml`：

```toml
[source.crates-io]
replace-with = 'rsproxy-sparse'

[source.rsproxy-sparse]
registry = "sparse+https://rsproxy.cn/index/"

[net]
git-fetch-with-cli = true
```

> 说明：使用 Cargo 的 **sparse 协议** 无需克隆几百 MB 的完整索引仓库，首次拉取依赖速度极快。

---

## 3. 编辑器推荐

- **VS Code**（免费轻量）：安装官方插件 **`rust-analyzer`** + **`Even Better TOML`**。
- **JetBrains RustRover**（教育邮箱免费申请全功能学生许可，调试与重构体验极佳）。

---

## 4. 可选优化：配置更快的链接器（`lld`）

> **为什么仓库默认不自带 `.cargo/config.toml`？**  
> 原版 `zero2prod` 在仓库中硬编码了 `lld` 链接器，导致未预装 `llvm/lld` 的新同学克隆后直接编译报错；另外原版 README 中提到的 macOS `zld` 早已停止维护。本仓库将其改为可选模板 `.cargo/config.toml.example`（`.gitignore` 已忽略 `.cargo/config.toml`），保证默认开箱即编。

当你进入中后期阶段、觉得链接耗时变长时，可以按平台安装 `lld` 后复制 `.cargo/config.toml.example` 为 `.cargo/config.toml`：

- **macOS (Apple Silicon / Intel)**：`brew install llvm`
- **Ubuntu / WSL2**：`sudo apt-get update && sudo apt-get install -y clang lld`
- **Arch Linux**：`sudo pacman -S clang lld`

---

## 5. 日常开发与提交前四件套（养成工程习惯）

每次修改完代码或完成拓展练习后，养成顺手跑一遍以下四条命令的习惯（与 `.github/workflows/ci.yml` 完全一致）：

```bash
# 1. 自动格式化代码
cargo fmt

# 2. 静态检查（Clippy 会教你写出更地道的 Rust）
cargo clippy --all-targets -- -D warnings

# 3. 运行全量单元测试与集成测试
cargo test

# 4. 生成并预览本项目 Rustdoc 文档（校验文档注释无断链与告警）
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --open
```

---

## 6. 数据库与 `sqlx-cli` 配置（Stage 02 起需要）

从 **Stage 02** 起项目接入 PostgreSQL 15，请安装 Docker（或 Docker Desktop / OrbStack）与 `sqlx-cli`（统一使用 `~0.8` 版本，而非原版旧 README 中的 `~0.7`）：

```bash
cargo install --version="~0.8" sqlx-cli --no-default-features --features rustls,postgres
```

一键启动、重置或清理本地数据库容器：

```bash
# 方式 A（推荐）：使用 docker compose 启动容器，再跳过 Docker 步骤执行迁移
docker compose up -d
SKIP_DOCKER=true ./scripts/init_db.sh

# 方式 B：直接运行脚本初始化（自动拉起或复用容器并执行迁移）
./scripts/init_db.sh

# 彻底清理数据库容器及其匿名数据卷（别名：down / rm）
./scripts/init_db.sh clean

# 一键清空旧容器并重新初始化（切回早期分支或清空测试临时库时很好用）
./scripts/init_db.sh reset
```

> **提示**：如修改了 `sqlx::query!` 内的 SQL 语句，在提交前请运行 `cargo sqlx prepare --workspace -- --all-targets` 更新 `.sqlx/` 离线查询快照，确保离线 `clippy` 与 Docker 构建正常通过。

---

## 7. 进阶工程工具（Stage 09 / Stage 10）

- **Redis 7（Stage 09 起）**：直接运行 `docker compose up -d` 会同时拉起 PostgreSQL 15 与 Redis 7，无需额外配置（也可用 `./scripts/init_redis.sh` 单独拉起）。
- **测试覆盖率报告（Stage 10 可选）**：
  ```bash
  rustup component add llvm-tools-preview
  cargo install cargo-llvm-cov
  cargo llvm-cov --all-features --workspace --html --open
  ```
- **依赖漏洞审计（Stage 10 可选，规则见根目录 `deny.toml`）**：
  ```bash
  cargo install cargo-deny
  cargo deny check advisories
  ```
