# Stage 03：容器化交付、12-Factor 分层配置与无服务器 CD

> 分支：`stage-03-docker-and-offline-build` ｜ 增量对比：`git diff stage-02-db-and-config..stage-03-docker-and-offline-build`

---

## 为什么还没写完业务，现在就要谈部署与容器化？

市面上大多数后端教程把“部署上线”扔到最后一章，但原书刻意在项目极早期就把服务推上线，背后有一个硬核的工程判断： **持续部署（Continuous Deployment）不是开发完再补的手续，它会反过来塑造你的架构决策与开发习惯。** 不把“怎么打包、怎么连生产库、怎么改配置、怎么跑迁移”纳入视野，后面谈零停机迁移、配置脱敏、日志采集都是空中楼阁。

本仓库把原书依赖付费云平台（DigitalOcean App Platform）的 `spec.yaml` 替换成了纯 **GitHub Actions 无服务器 CD** ——重点在于从现在开始练熟 **“每次提交自动构建真实镜像 → 独立跑迁移 → 拉起容器冒烟验证”** 这套持续交付肌肉。

---

## 为什么需要 Docker？先把离线编译坑踩透

开发环境和生产环境天生是两个世界，只靠拷代码到服务器上跑迟早遇到 *“在我机器上明明好好的”* 和环境漂移。 **Docker 容器** 把应用连同运行环境一起写成 `Dockerfile`，打包成自包含、可复现的镜像。

<details>
<summary>补充：什么是 Docker 构建上下文（Build Context）与 <code>.dockerignore</code>？</summary>

执行 `docker build -t zero2prod:local .` 时，末尾的 `.` 叫做 **构建上下文（Build Context）** 。容器构建完全隔离，Docker 引擎会先把构建上下文里的文件打包发给构建器，`Dockerfile` 中的 `COPY` 只能看到上下文以内的文件。

如果不加限制，本地动辄几个 GB 的 `target/`、`tests/`、`.env` 都会被塞进上下文，既拖慢构建又可能泄漏本地配置。因此根目录新增了 `.dockerignore`，提前挡掉与构建二进制无关的目录。

</details>

### 为什么在容器里 `cargo build` 会立刻被 `sqlx::query!` 拦下？

`sqlx::query!` 在编译期需要连上 PostgreSQL 校验 SQL，但 `docker build` 运行在隔离的构建环境里，连不到宿主机的本地数据库，编译会直接报错 `Cannot assign requested address`。

强行折腾 `--network=host` 连宿主机不仅在 macOS 下坑多，还破坏了“任何机器拿到代码都能离线复现镜像”的原则。正确的解法是 **`sqlx` 离线模式（Offline Mode）** ：
1. 在本地连着数据库时运行 `cargo sqlx prepare --workspace -- --all-targets`，将编译期校验元数据缓存到 `.sqlx/` 并提交进 Git；
2. 在 `Dockerfile` 中设置 `ENV SQLX_OFFLINE=true`，编译时直接读取 `.sqlx/` 完成校验，不再需要活库；
3. CI 流水线（`.github/workflows/ci.yml`）在每次提交执行 `cargo sqlx prepare --workspace --check -- --all-targets`，防止改了 SQL 却忘更新 `.sqlx/`。

---

## 把镜像跑起来后，会立刻撞上的两个现实问题

镜像编出来了，直接 `docker run` 往往还会接连踩坑——原书 5.3.4～5.4.4 节正是顺着这些真实报错，把配置体系升级到了云原生 12-Factor 标准：

### 1. 明明加了 `-p 8000:8000`，为什么 `curl` 还是 `Connection refused`？
Stage 02 的 `configuration/local.yaml` 监听的是 `127.0.0.1`（回环地址），只接受 **容器内部** 发来的连接；宿主机发进来的请求在容器看来属于外部网卡流量，直接被拒。因此在容器/生产环境中必须监听 **`0.0.0.0`** （接受任意网卡连接），而本地开发出于最小暴露原则继续监听 `127.0.0.1`——这就倒逼配置按环境分层。

### 2. 分层配置 + 环境变量注入：为什么不能把密码和参数写死在镜像里？
打开 `src/configuration.rs` 与 `configuration/` 目录下的三个 YAML 文件（`base.yaml`、`local.yaml`、`production.yaml`），配置加载遵循清晰的覆盖优先级：

```text
configuration/base.yaml（所有环境共享的默认值）
  ↓ 覆盖
configuration/{local|production}.yaml（由 APP_ENVIRONMENT 决定，Dockerfile 中设为 production）
  ↓ 覆盖
APP_* 环境变量（前缀 APP_、层级分隔符 __，如 APP_DATABASE__HOST=smoke-pg）
```

引入 `APP_*` 环境变量覆盖有两大工程价值：
- **敏感信息不进仓库、同镜像跨环境复用** ：生产数据库地址和密码绝不进 Git、也不打死在镜像里；同一份镜像注入不同环境变量，就能无缝跑在本地、CI 冒烟环境和云集群；
- **故障响应速度** ：完整重编一次 Rust release 镜像可能要十来分钟，靠环境变量覆盖只需几秒钟重启容器即可生效。

<details>
<summary>补充：配置反序列化与安全细节（<code>serde-aux</code>、<code>Secret&lt;T&gt;</code> 与 <code>require_ssl</code>）</summary>

- **环境变量全是字符串** ：`config` crate 从环境变量读出来的 `"9000"` 是字符串而非数字，直接反序列化成 `u16` 会失败，因此端口号字段标注了 `#[serde(deserialize_with = "deserialize_number_from_string")]`（来自 `serde-aux`）；
- **密码防呆** ：数据库密码改用 `secrecy::Secret<String>` 包装——它的 `Debug` 实现永远只打印 `[REDACTED]`，想拿明文必须显式调用 `.expose_secret()`，用类型系统防止密码被误打进日志；
- **传输加密** ：`DatabaseSettings` 增加了 `require_ssl` 开关，本地设为 `false`（`PgSslMode::Prefer`，优先加密、不支持时回退明文），生产设为 `true`（`PgSslMode::Require`，强制 TLS 加密通信）。

</details>

---

## 镜像瘦身与极速构建：多阶段构建 + `cargo-chef`

朴素的 Rust Dockerfile（直接 `FROM rust` →`COPY . .` →`cargo build --release`）有两个致命痛点： **镜像巨大（2GB+）** ，且 **改一行代码就要重编全部依赖（耗时十几分钟）** 。

### 多阶段构建（Multi-stage Build）：把镜像压到 ~100MB
Rust 编译产出的二进制几乎自包含，运行时不需要 `rustc`/`cargo` 和源码。打开 `Dockerfile`，最后的 `runtime` 阶段基于极简的 `debian:bookworm-slim`，只装运行时必需的 `openssl` 和 `ca-certificates`，然后通过 `COPY --from=builder` **只把单个可执行文件 `zero2prod` 和 `configuration/` 拷过来** ，前面构建阶段全部丢弃（原书实测从 2.31GB 压到不到 90MB），拉取、扩容和冷启动都大幅提速。

### 用 `cargo-chef` 缓存 200+ 个第三方依赖
`cargo` 原生没有类似 `pip install -r requirements.txt` 的「只编依赖」命令，原书作者维护的 `cargo-chef` 正是为了补齐这块短板。看 `Dockerfile` 前三个阶段如何利用 **多阶段构建的缓存隔离特性** ：

1. **`chef` 阶段** ：准备带 `cargo-chef`、`clang`、`lld` 的基础构建镜像；
2. **`planner` 阶段** ：`COPY . .` 并运行 `cargo chef prepare --recipe-path recipe.json`，把依赖树抽象成确定性的配方文件 `recipe.json`；
3. **`builder` 阶段** ：从 `planner` 拷入 `recipe.json`（及固定工具链版本的 `rust-toolchain.toml`），执行 `cargo chef cook --release` 预编译全部第三方依赖；最后再 `COPY . .` 离线编译业务代码。

精妙之处在于： **不同构建阶段拥有独立的缓存链，彼此只在 `COPY --from` 处通过文件校验和关联。** 当你只改了 `src/` 里的一行业务代码时，`planner` 会重跑，但算出来的 `recipe.json` 内容不变——于是 `builder` 阶段耗时的 `cargo chef cook` 直接命中缓存，秒级跳过 200+ 个依赖的编译！

<details>
<summary>补充：Docker 镜像层缓存的基础原理</summary>

Docker 中每一条 `RUN` /`COPY` 都会生成一个可缓存的 **镜像层（Layer）** 。只要该层的输入文件校验和与指令没变，Docker 就复用缓存；但只要某一行失效，它 **后面所有层** 的缓存都会跟着失效。

在 Python / Node.js 里，常见套路是先 `COPY requirements.txt` →`RUN pip install` → 再 `COPY src/`，从而把变动频率低的依赖安装挡在前面。`cargo-chef` 本质上就是在 Rust 生态里复刻了这一分层缓存技巧。

</details>

---

## 无服务器 CD 与「独立发布前迁移」

打开 `.github/workflows/cd.yml`，本阶段接入了不依赖任何付费云主机的持续交付流水线：

- **每次 Push / PR** ：用 `Dockerfile` 构建真实生产镜像，在 Runner 内部建临时 Docker 网络，先拉起 `postgres:15` 并用 `sqlx-cli` **独立执行数据库迁移** ，再启动 `zero2prod:smoke` 容器，用 `curl` 真实请求 `/health_check` 做端到端冒烟测试——彻底杜绝「本地 `cargo run` 正常，打成镜像却起不来」的事故；
- **仅在打 `v*` 版本 Tag 时** ：冒烟通过后用内置 `GITHUB_TOKEN` 自动推送语义化版本镜像至 GitHub Container Registry（`ghcr.io`），零额外密钥配置。

> **云原生部署关键细节** ：数据库迁移放在启动应用容器 **之前** 独立执行，而不是写死在 `main()` 启动时自动跑迁移——这样可以避免生产环境多副本滚动升级时并发争抢建表锁，也便于迁移失败时第一时间熔断发布。

---

## 本地验证与动手实践

```bash
# 1. 运行全部单元测试与集成测试（需本地 PostgreSQL 已启动）
cargo test

# 2. 离线检查格式、Clippy 与 Rustdoc
cargo fmt --all -- --check
SQLX_OFFLINE=true cargo clippy --all-targets -- -D warnings
SQLX_OFFLINE=true RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --open

# 3. （可选）本地体验多阶段生产镜像构建
docker build -t zero2prod:local .
```

### 思考题
1. **配置优先级与反序列化排查** ：假设 `configuration/local.yaml` 配了 `port: 8000`，启动时又传入 `APP_APPLICATION__PORT=9000`，最终监听哪个端口？如果误设成 `APP_APPLICATION__PORT=abc`，程序会在哪一步失败？
2. **缓存命中实验** ：在本地完整 `docker build -t zero2prod:local .` 一次后，随便往 `src/routes/health_check.rs` 加一行注释再重新 `docker build`，观察输出日志中 `cargo chef cook` 这一步是否出现 `CACHED`。

### 动手练习（建议在本地练习分支 `practice/stage-03` 完成）

#### 练习 1：为 `DatabaseSettings` 补写 SSL 模式单元测试
在 `src/configuration.rs` 末尾的 `#[cfg(test)] mod tests` 中，已经示范了针对 `Environment` 枚举的毫秒级单元测试（无需启动数据库）。请继续新增 `database_connect_options_respects_require_ssl`，分别构造 `require_ssl: true` 与 `false` 两个配置，调用 `.without_db().get_ssl_mode()` 断言前者为 `PgSslMode::Require`、后者为 `PgSslMode::Prefer`。

<details>
<summary>参考骨架代码</summary>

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

    let prod_opts = make_settings(true).without_db();
    let local_opts = make_settings(false).without_db();
    todo!("断言 prod_opts 与 local_opts 的 get_ssl_mode() 结果")
}
```

</details>

#### 练习 2：给 `Dockerfile` 增加 `HEALTHCHECK` 并演练容器化编排
1. 修改 `Dockerfile` 的 `runtime` 阶段，补充安装 `curl` 并添加 `HEALTHCHECK` 指令定期探测 `http://127.0.0.1:8000/health_check`（同时思考：在精简运行时镜像里装 `curl` 会带来什么体积/安全权衡？）；
2. （可选）修改 `docker-compose.yml`，把 `zero2prod` 服务本身也编排进去，通过 `environment` 注入 `APP_DATABASE__HOST=postgres` 与 `APP_DATABASE__REQUIRE_SSL=false`，体验一条命令拉起「应用容器 + 数据库容器」整套环境。

<details>
<summary>延伸查阅：本阶段涉及的 Rust 语言项</summary>

涉及 `enum` 穷尽匹配、`TryFrom`/`try_into()` 标准转换 Trait、`#[cfg(test)]` 条件编译时，可查阅《Programming Rust》（第 2 版）Ch.8 / Ch.10 / Ch.13，或 [microsoft/RustTraining](https://github.com/microsoft/RustTraining) 的 `c-cpp-book` 与 `engineering-book`。

</details>
