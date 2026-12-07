# Stage 03：Docker 多阶段构建、离线编译与无服务器 CD

> **所属分支**：`stage-03-docker-and-offline-build`  
> **对应学习内容**：Linux 与 Docker 容器化、云原生 12 要素配置、自动化持续交付（建议在学完 Docker 基础命令与 `Dockerfile` 后阅读）  
> **对比上一阶段变动**：`git diff stage-02-db-and-config..stage-03-docker-and-offline-build`

---

## 1. 当前阶段现状与新增实现

本阶段把 Stage 02 的服务推进到**随时可交付的容器化形态**，并去除原书对付费云平台（DigitalOcean）的依赖，改用纯 GitHub Actions 实现无服务器持续交付（CD）：

- **12-Factor 配置与敏感信息保护**：支持按 `APP_ENVIRONMENT` 自动切换 `local.yaml` / `production.yaml`，支持通过 `APP_*` 环境变量覆盖任意字段，并用 `secrecy::Secret` 包装数据库密码防止误打印到日志。
- **多阶段生产镜像**：引入 `cargo-chef` 分离「依赖编译层」与「业务源码编译层」，结合 `SQLX_OFFLINE=true` 实现无活库环境下的离线编译，最终产出基于 `debian:bookworm-slim` 的精简运行时镜像。
- **无服务器 CD 流水线**：常规 Push / PR 自动构建镜像，先通过 `sqlx-cli` 执行独立发布前数据库迁移，再在容器网络内启动生产镜像验证 `/health_check` 冒烟测试；**仅在打 `v*` Tag 时**自动推送镜像至 GitHub Container Registry（`ghcr.io`）。

### 本阶段新增 / 核心修改文件

| 文件 | 变更类型 | 职责 |
| :--- | :---: | :--- |
| [src/configuration.rs](../../src/configuration.rs) | 修改 | 新增 `Environment` 枚举、`APP_*` 环境变量覆盖、`Secret<String>` 与 `require_ssl`、新增单元测试 |
| [configuration/production.yaml](../../configuration/production.yaml) | 新增 | 生产环境配置（监听 `0.0.0.0`、默认强制 TLS 连接数据库） |
| [Dockerfile](../../Dockerfile) & [.dockerignore](../../.dockerignore) | 新增 | `cargo-chef` 缓存分层 + `SQLX_OFFLINE=true` + `debian-slim` 精简运行时镜像 |
| [.github/workflows/cd.yml](../../.github/workflows/cd.yml) | 新增 | 镜像构建 + 容器化冒烟测试 + `v*` Tag 推送 GHCR |

---

## 2. 核心工程、测试与文档设计

### ① 为什么 Rust 镜像要用 `cargo-chef` 多阶段构建 + `SQLX_OFFLINE=true`？
- **缓存痛点**：如果在 `Dockerfile` 里直接 `COPY . . && cargo build --release`，每次改一行业务代码都会导致 200+ 个第三方依赖从头编译，耗时几十分钟。`cargo-chef` 把依赖列表抽成 `recipe.json` 单独编译一层，只要 `Cargo.lock` 没变就能秒级命中 Docker 缓存。
- **镜像瘦身**：最终运行阶段只复制编译好的 `zero2prod` 二进制和 `configuration/` 到 `debian:bookworm-slim`（对照 Go 的多阶段静态构建），不带 `rustc`/`cargo` 与源码。
- **离线 SQL 校验**：Docker 构建阶段没有活的 PostgreSQL 实例，开启 `ENV SQLX_OFFLINE=true` 后，`sqlx::query!` 直接读取提交在仓库里的 `.sqlx/` 元数据完成编译期校验。

### ② 12-Factor 配置与「同镜像跨环境」
- 生产环境不应把密码、公网主机名写死在镜像里。通过 `APP_ENVIRONMENT=production` + `APP_DATABASE__HOST=...` 环境变量注入，**同一个镜像**可以在本地、CI 冒烟测试与任意云集群中无缝切换。
- 数据库密码使用 `Secret<String>` 包装：它的 `Debug` 实现永远只输出 `[REDACTED]`，只有显式调用 `.expose_secret()` 才能拿到明文，用类型系统防呆。

### ③ 不依赖真实云服务器的 CD 验证与「独立发布前迁移」
- 很多同学没有长期稳定的云服务器，但工程交付意识同样可以落地：[.github/workflows/cd.yml](../../.github/workflows/cd.yml) 在每次提交时都会真正打包出 Docker 镜像、先用 `sqlx-cli` 对临时 Postgres 容器执行独立迁移，再拉起应用容器验证 `/health_check`。
- 把数据库迁移作为**应用启动前的独立发布步骤**（而不是写死在 `main()` 启动时自动执行），能避免多副本滚动发布时多个容器同时争抢建表锁，是云原生部署的重要最佳实践。

---

## 3. 阅读无障碍：本阶段关键 Rust 语言项

| 出现的写法 | 读代码时怎么理解（够用版） | 自行深入查阅 |
| :--- | :--- | :--- |
| `pub enum Environment { Local, Production }` + `match` | 枚举把所有合法取值收敛成有限集合；`match` 强制覆盖所有分支，漏写一种环境编译就会报错 | 《Programming Rust》Ch.10<br>`microsoft/RustTraining` (`c-cpp-book`) |
| `impl TryFrom<String> for Environment` + `.try_into()` | Rust 标准库中「可能失败的类型转换」契约，返回 `Result<Self, Error>`；实现 `TryFrom` 后会自动获得 `.try_into()` | 《Programming Rust》Ch.13<br>`microsoft/RustTraining` (`c-cpp-book`) |
| `Secret<String>` 与 `.expose_secret()` | 第三方库 `secrecy` 提供的安全包装类型，防止敏感值被意外格式化打印，需要明文时必须显式解包 | 工程实践（Newtype 封装预告，Stage 05 深入） |
| `#[cfg(test)] mod tests` | 条件编译属性：仅在运行 `cargo test` 时编译该模块，**单元测试**通常就近写在被测文件末尾，零开销不打进生产二进制 | 《Programming Rust》Ch.8<br>`microsoft/RustTraining` (`engineering-book`) |

---

## 4. 本地验证与小练习

```bash
# 运行全部单元测试与集成测试（需本地 Postgres 已启动）
cargo test

# 离线检查格式、Clippy 与 Rustdoc
cargo fmt --all -- --check
SQLX_OFFLINE=true cargo clippy --all-targets -- -D warnings
SQLX_OFFLINE=true RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --open

# （可选）本地体验构建生产镜像
docker build -t zero2prod:local .
```

### 思考题
1. **配置优先级排查**：假设 `configuration/local.yaml` 中配置了 `port: 8000`，同时启动时设置了环境变量 `APP_APPLICATION__PORT=9000`，最终监听哪个端口？如果再把 `APP_APPLICATION__PORT` 设成 `"not_a_number"`，程序会在哪一行报错？
2. **容器网络与监听地址**：为什么 `configuration/local.yaml` 监听 `127.0.0.1`，而 `configuration/production.yaml` 必须监听 `0.0.0.0`？如果在 Docker 容器里继续监听 `127.0.0.1`，宿主机 `curl http://127.0.0.1:8000/health_check` 会发生什么？

---

### 动手练习（建议在本地练习分支 `practice/stage-03` 完成）

#### 练习 1：为 `DatabaseSettings` 补充 SSL 模式单元测试（训练单元测试意识）

- **任务目标**：验证 `DatabaseSettings::without_db()` 会根据 `require_ssl` 字段正确切换 SSL 模式，同时体会如何为纯配置逻辑编写**无需启动数据库、毫秒级完成**的单元测试。
- **需修改文件**：[src/configuration.rs](../../src/configuration.rs)
- **修改要求**：
  1. 在文件末尾的 `#[cfg(test)] mod tests` 中新增测试函数 `database_connect_options_respects_require_ssl`。
  2. 分别构造 `require_ssl: true` 和 `require_ssl: false` 两个 `DatabaseSettings` 实例。
  3. 调用 `.without_db()`，结合 `PgConnectOptions::get_ssl_mode()` 断言前者为 `PgSslMode::Require`、后者为 `PgSslMode::Prefer`（提示：检查 `sqlx::postgres::PgConnectOptions` 是否暴露了只读 getter，或通过 `Debug` 输出/方法验证）。
- **参考骨架代码**（追加到 `src/configuration.rs` 的 `mod tests` 中）：
  ```rust
  #[test]
  fn database_connect_options_respects_require_ssl() {
      use secrecy::Secret;
      use sqlx::postgres::PgSslMode;

      let make_settings = |require_ssl| super::DatabaseSettings {
          username: "postgres".to_string(),
          password: Secret::new("password".to_string()),
          port: 5432,
          host: "127.0.0.1".to_string(),
          database_name: "newsletter".to_string(),
          require_ssl,
      };

      // 提示：PgConnectOptions 提供 .get_ssl_mode() 方法（若需确认可用 cargo doc 查看）
      let prod_opts = make_settings(true).without_db();
      let local_opts = make_settings(false).without_db();
      todo!("断言 prod_opts 与 local_opts 对应的 PgSslMode")
  }
  ```

#### 练习 2：给 `Dockerfile` 补充 `HEALTHCHECK` 与环境变量覆盖演练（训练容器化工程意识）

- **任务目标**：让镜像自带健康检查元信息，使 Docker / 编排系统能自动感知容器是否存活。
- **需改动文件清单**：
  1. **修改** [Dockerfile](../../Dockerfile)：在 `runtime` 阶段安装极轻量的 `curl`（或保持最小化镜像并在注释中权衡利弊），并添加 `HEALTHCHECK` 指令探测 `http://127.0.0.1:8000/health_check`。
  2. **修改** [docker-compose.yml](../../docker-compose.yml)（可选）：尝试把 `zero2prod` 服务本身也作为第二个 service 编排进 `docker-compose.yml`，通过 `depends_on` + `environment` 注入 `APP_DATABASE__HOST=postgres` 与 `APP_DATABASE__REQUIRE_SSL=false` 一键拉起整套服务。
- **参考骨架片段**（`Dockerfile` 的 `runtime` 阶段）：
  ```dockerfile
  # 在 apt-get install 中补充 curl，并新增 HEALTHCHECK：
  HEALTHCHECK --interval=10s --timeout=3s --start-period=5s --retries=3 \
      CMD curl -sf http://127.0.0.1:8000/health_check || exit 1
  ```

- **验收标准**：
  ```bash
  cargo fmt --all -- --check
  SQLX_OFFLINE=true cargo clippy --all-targets -- -D warnings
  cargo test
  SQLX_OFFLINE=true RUSTDOCFLAGS="-D warnings" cargo doc --no-deps
  ```
