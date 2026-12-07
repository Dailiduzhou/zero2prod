# Stage 02：配置分层、表单反序列化与编译期 SQL 校验

> **所属分支**：`stage-02-db-and-config`  
> **前置建议**：已掌握关系型数据库 SQL 基础并**完成本地 Docker 安装**（本阶段通过 `docker compose` 一键启动 PostgreSQL 15，无需手工折腾物理机安装）  
> **对应学习内容**：关系型数据库与 SQL、ORM 与分层架构、PostgreSQL 入门  
> **对比上一阶段变动**：`git diff stage-01-web-skeleton..stage-02-db-and-config`

---

## 1. 当前阶段现状与新增实现

在 Stage 01 最小 HTTP 骨架的基础上，本阶段正式接入 **PostgreSQL 数据库** 与 **YAML 配置文件**，实现了项目的第一个真实写入接口：

- **分层配置加载**：将监听地址、端口与数据库连接参数从硬编码抽离到 `configuration/base.yaml` + `local.yaml`，反序列化为强类型 `Settings`。
- **数据库迁移管理**：通过 `migrations/` 下的 SQL 脚本声明式创建 `subscriptions` 表，提供 `docker-compose.yml` 与 `scripts/init_db.sh` 一键拉起本地数据库。
- **订阅写入接口 `POST /subscriptions`**：解析 `application/x-www-form-urlencoded` 表单，并用 `sqlx::query!` 将订阅者持久化到 PostgreSQL（缺参返回 `400`，入库成功返回 `200`）。
- **测试数据隔离**：`spawn_app()` 为每个集成测试动态创建独立 UUID 数据库并自动跑迁移，并发测试彼此零污染。

### 本阶段新增 / 核心修改文件

| 文件 | 变更类型 | 职责 |
| :--- | :---: | :--- |
| [configuration/base.yaml](../../configuration/base.yaml) & [local.yaml](../../configuration/local.yaml) | 新增 | 端口与 PostgreSQL 分层配置文件 |
| [src/configuration.rs](../../src/configuration.rs) | 新增 | 读取 YAML 并反序列化为 `Settings` / `DatabaseSettings` |
| [migrations/20200823135036_create_subscriptions_table.sql](../../migrations/20200823135036_create_subscriptions_table.sql) | 新增 | 创建 `subscriptions` 表的首个 Migration |
| [src/routes/subscriptions.rs](../../src/routes/subscriptions.rs) | 新增 | `POST /subscriptions` 表单反序列化与 `sqlx::query!` 入库 |
| [src/startup.rs](../../src/startup.rs) & [src/main.rs](../../src/main.rs) | 修改 | 注入 `PgPool` 连接池（`web::Data`）并从配置读取监听地址 |
| [tests/api/helpers.rs](../../tests/api/helpers.rs) | 修改 | 为每个用例动态建库并自动 `sqlx::migrate!` |
| [tests/api/subscriptions.rs](../../tests/api/subscriptions.rs) | 新增 | 合法提交落库校验 + 表格驱动缺参 `400` 测试 |
| [docker-compose.yml](../../docker-compose.yml) & [scripts/init_db.sh](../../scripts/init_db.sh) | 新增 | 本地一键启动 PostgreSQL 15 与执行迁移 |
| `.sqlx/` & [.env](../../.env) | 新增 | `sqlx` 编译期 SQL 离线快照与本地默认 `DATABASE_URL` |

---

## 2. 核心工程、测试与文档设计

### ① 编译期 SQL 校验（`sqlx::query!`）vs Go 的 GORM
- 在 Go 里用 `GORM` 或 `database/sql` 写 SQL，表名拼错、列名写错或字段类型不匹配往往要等到**程序运行、接口被请求到**才会暴露。
- `sqlx::query!` 在 `cargo build` 阶段直接连接数据库（或读取 `.sqlx/` 离线快照）做真实校验：只要字段名、SQL 语法、参数类型有一处对不上，**编译直接报错**，同时不需要写繁琐的 ORM Model 映射。

### ② 为什么集成测试要「每个用例建一个随机库」？
- 后端新手写集成测试最常见的坑是所有用例共用同一个开发库：用例 A 插入了 `ursula@gmail.com`，用例 B 再插同邮箱就撞唯一索引失败，顺序一变测试就玄学挂掉。
- [tests/api/helpers.rs](../../tests/api/helpers.rs) 在每次 `spawn_app()` 时用 UUID 生成全新库名并运行 `sqlx::migrate!("./migrations")`，彻底保证测试用例**独立、可并发、可重复**。

### ③ 表格驱动测试（Table-Driven Test）
- [tests/api/subscriptions.rs](../../tests/api/subscriptions.rs) 中把多组缺参输入放进 `Vec` 循环断言，并在 `assert_eq!` 里附带自定义失败提示信息——与你在 Go 测试中常用的 Table-Driven Test 完全一脉相承。

---

## 3. 阅读无障碍：本阶段关键 Rust 语言项

> 仅列本阶段新增、且可能影响顺畅读代码的 4 个核心概念，点到为止。

| 出现的写法 | 读代码时怎么理解（够用版） | 自行深入查阅 |
| :--- | :--- | :--- |
| `#[derive(serde::Deserialize, Clone)]` | 编译期自动生成代码（派生宏）：`Deserialize` 让结构体能从 YAML / HTTP 表单反序列化（类似 Go struct tag），`Clone` 允许显式复制值 | 《Programming Rust》Ch.13, Ch.21<br>`microsoft/RustTraining` (`c-cpp-book`) |
| `web::Data<PgPool>` 与 `move \|\| { ... }` | `web::Data` 内部用原子引用计数 `Arc` 包装连接池，`.clone()` 只复制指针不复制底层连接；`move` 把外层变量所有权移进闭包供多线程共享 | 《Programming Rust》Ch.14, Ch.19<br>`microsoft/RustTraining` (`c-cpp-book`) |
| `impl DatabaseSettings { pub fn with_db(&self) ... }` | 为结构体挂载方法（对应 Go 的值/指针接收者 `func (d *DatabaseSettings) ...`）；`&self` 表示只读借用自身 | 《Programming Rust》Ch.9<br>`microsoft/RustTraining` (`c-cpp-book`) |
| `match expr { Ok(_) => ..., Err(e) => ... }` | 模式匹配，强制你同时处理成功和失败分支；此处暂用 `println!` 打印错误并返回 500，后续阶段会升级为结构化日志与专业错误体系 | 《Programming Rust》Ch.10<br>`microsoft/RustTraining` (`c-cpp-book`) |

---

## 4. 本地验证与小练习

```bash
# 1. 启动本地 PostgreSQL 15 并执行迁移（首次需安装 sqlx-cli ~0.8，见 docs/SETUP_CN.md）
docker compose up -d
SKIP_DOCKER=true ./scripts/init_db.sh

# 2. 运行全部测试（含动态建库与落库断言）
cargo test

# 3. 离线模式下验证格式、静态检查与文档（无需连库）
cargo fmt --all -- --check
SQLX_OFFLINE=true cargo clippy --all-targets -- -D warnings
SQLX_OFFLINE=true RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --open
```

### 思考题
1. **编译期校验体验**：试着把 [src/routes/subscriptions.rs](../../src/routes/subscriptions.rs) 中的 `INSERT INTO subscriptions` 故意改成 `INSERT INTO subscription`（少一个 `s`），然后运行 `cargo check`（在线模式）与 `SQLX_OFFLINE=true cargo check`（离线模式），观察两种模式分别报什么错（测试完记得改回）。
2. **连接池共享**：在 [src/startup.rs](../../src/startup.rs) 中，为什么要在 `HttpServer::new(move || ...)` **外面**先调用 `web::Data::new(db_pool)`，而不是在闭包里面每次都 `web::Data::new(db_pool.clone())`？

---

### 动手练习（建议在本地练习分支 `practice/stage-02` 完成）

#### 练习 1：补充「重复邮箱订阅」的边界集成测试（训练测试意识）

- **任务目标**：观察迁移文件 [migrations/20200823135036_create_subscriptions_table.sql](../../migrations/20200823135036_create_subscriptions_table.sql) 中 `email TEXT NOT NULL UNIQUE` 约束——同一个邮箱连续提交两次 `POST /subscriptions` 时，接口当前表现是什么？用黑盒集成测试把它固化下来。
- **需修改文件**：[tests/api/subscriptions.rs](../../tests/api/subscriptions.rs)
- **修改要求**：
  1. 新增测试函数 `subscribe_returns_a_500_for_duplicate_email`。
  2. 用同一个 `body` 向 `/subscriptions` 发送两次 `POST` 请求。
  3. 断言第一次返回 `200`，第二次因触发数据库唯一约束返回 `500`（并思考：真实业务里重复订阅应该返回 `500` 吗？留着这个疑问到 Stage 07 错误处理再揭晓！）。
- **参考骨架代码**（追加到 `tests/api/subscriptions.rs`）：
  ```rust
  #[tokio::test]
  async fn subscribe_returns_a_500_for_duplicate_email() {
      // Arrange
      let app = spawn_app().await;
      let client = reqwest::Client::new();
      let body = "name=le%20guin&email=ursula_le_guin%40gmail.com";

      // Act 1：首次订阅应当成功
      let first_response = client
          .post(format!("{}/subscriptions", app.address))
          .header("Content-Type", "application/x-www-form-urlencoded")
          .body(body)
          .send()
          .await
          .expect("Failed to execute first request.");
      assert_eq!(200, first_response.status().as_u16());

      // Act 2 & Assert：再次用同一邮箱订阅，断言返回 500 Internal Server Error
      todo!("发送第二次相同请求并断言返回状态码为 500")
  }
  ```

#### 练习 2：给 `TestApp` 抽取复用请求方法（重构测试代码）

- **任务目标**：观察 [tests/api/subscriptions.rs](../../tests/api/subscriptions.rs) 里两次重复写了构建 `POST /subscriptions` 请求的样板代码。把发送订阅请求封装成 `TestApp::post_subscriptions` 方法，让测试主体更干净。
- **需改动文件清单**：
  1. **修改** [tests/api/helpers.rs](../../tests/api/helpers.rs)：为 `TestApp` 添加 `impl TestApp` 块与 `pub async fn post_subscriptions(&self, body: String) -> reqwest::Response`（并写上 1 行 `///` Rustdoc）。
  2. **修改** [tests/api/subscriptions.rs](../../tests/api/subscriptions.rs)：将测试中手写的 `reqwest::Client::new().post(...)` 替换为 `app.post_subscriptions(body.into()).await`。
- **参考骨架代码**（追加到 `tests/api/helpers.rs`）：
  ```rust
  impl TestApp {
      /// 向测试服务的 `POST /subscriptions` 发送表单请求。
      pub async fn post_subscriptions(&self, body: String) -> reqwest::Response {
          // 提示：使用 reqwest::Client::new() 发送 POST，记得带上
          // header("Content-Type", "application/x-www-form-urlencoded")
          todo!("实现 post_subscriptions 辅助方法")
      }
  }
  ```

- **验收标准**：
  ```bash
  cargo fmt --all -- --check
  SQLX_OFFLINE=true cargo clippy --all-targets -- -D warnings
  cargo test
  SQLX_OFFLINE=true RUSTDOCFLAGS="-D warnings" cargo doc --no-deps
  ```
