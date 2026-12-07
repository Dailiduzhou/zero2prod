# Stage 02：表单解析、PostgreSQL 持久化与测试数据隔离

> 分支：`stage-02-db-and-config` ｜ 增量对比：`git diff stage-01-web-skeleton..stage-02-db-and-config`  
> 前置提醒：本阶段开始通过 Docker 运行本地 PostgreSQL 15，请先完成本地 Docker 与 `sqlx-cli ~0.8` 安装（见 [SETUP_CN.md](../SETUP_CN.md)）。

---

## 把第一条用户故事落到实处

Stage 01 用零业务的 `/health_check` 跑通了骨架和测试脚手架。现在正式推进第一条用户故事：

> 作为博客访客，我希望能够订阅邮件列表，以便在有新文章发布时收到邮件通知。

具体到后端接口，就是实现 `POST /subscriptions`：接收前端以 `application/x-www-form-urlencoded` 编码提交的 `name` 和 `email` 表单字段。先敲定本阶段的最小接口契约：
- 表单同时包含合法的 `name` 和 `email` 时，存入数据库并返回 `200 OK`；
- 缺少 `name` 或 `email`（或都缺）时，返回 `400 Bad Request`。

<details>
<summary>补充：什么是 <code>application/x-www-form-urlencoded</code> 编码？</summary>

HTML 表单提交最常用的编码格式是 `application/x-www-form-urlencoded`——键值对用 `&` 拼接、键和值之间用 `=` 分隔、非字母数字字符做百分号转义。例如姓名 `le guin` 与邮箱 `ursula_le_guin@gmail.com` 会被编码为：

```text
name=le%20guin&email=ursula_le_guin%40gmail.com
```

</details>

---

## 先用测试把需求钉死，再认识「表格驱动测试」

动手写业务代码前，我们先在 `tests/api/subscriptions.rs` 中把上述契约写成两条黑盒集成测试：正常提交（`subscribe_returns_a_200_for_valid_form_data`）与缺参报错（`subscribe_returns_a_400_when_data_is_missing`）。

在缺参测试里，我们把三组非法载荷放进 `vec![...]` 里循环请求并断言——这就是 Go 社区也非常推崇的 **表格驱动测试（Table-Driven Test，又称参数化测试）** ，用来避免为同类边界用例复制粘贴大段重复测试代码。

<details>
<summary>补充：写表格驱动测试的两个实践细节</summary>

1. **失败信息必须指明是哪一组输入翻车了** ：如果在循环里只写 `assert_eq!(400, status)`，报错时你只能看到行号，不知道是缺邮箱还是缺姓名挂了。因此 `assert_eq!` 附带了自定义描述信息 `error_message`。
2. **手写循环的局限** ：原生 `for` 循环一旦在第一组用例 `panic`，测试就会立刻中止，不会继续报告后面几组的结果。虽然 `rstest` 等 crate 支持把每组数据拆成独立用例，但与 `#[tokio::test]` 搭配时往往不如原生循环直观，因此这里选择了最简单可靠的写法。

</details>

---

## 一行 `web::Form<FormData>` 背后：`FromRequest` 与 `serde` 做了什么？

打开 `src/routes/subscriptions.rs`，表单解析只写了一行参数：

```rust
#[derive(serde::Deserialize)]
pub struct FormData {
    email: String,
    name: String,
}

pub async fn subscribe(form: web::Form<FormData>, pool: web::Data<PgPool>) -> HttpResponse { ... }
```

明明没写手工解析代码，缺字段时为什么接口就自动返回 `400 Bad Request` 了？这背后是 `actix-web` 的 **提取器（Extractor）** 机制与 `serde` 生态在配合：

在 `actix-web` 里，路由处理函数的每个参数都必须实现 `FromRequest` Trait。收到请求后，框架会在 **进入 `subscribe` 之前** 依次执行各参数的 `from_request`——对于 `web::Form<FormData>`，它负责读取字节流并交给 `serde_urlencoded` 反序列化成 `FormData`。只要字段缺失或解析失败，框架直接返回 `400`，根本不会调用 `subscribe` 函数体。`web::Path`、`web::Query`、`web::Json` 都是同原理的提取器。

<details>
<summary>补充：<code>serde</code> 为什么既通用、又高效、还省事？</summary>

- **通用（格式解耦）** ：`serde` 定义了一套与具体格式无关的抽象数据模型和 `Serialize`/`Deserialize` Trait。只要结构体实现了 `Deserialize`，就能直接配合 `serde_urlencoded` 解析表单、配合 `config` 解析 YAML、配合 `serde_json` 解析 JSON；
- **高效（编译期单态化，零运行时反射）** ：Go 的 `encoding/json` 或 Gin 的 `ShouldBind` 往往依赖运行时反射读取 struct tag；Rust 没有运行时反射，而是靠编译期 **单态化（Monomorphization）** 为每个具体类型生成专用解析代码，既无中间拷贝也无反射开销；
- **省事（派生宏）** ：`#[derive(serde::Deserialize)]` 在编译期自动生成枯燥的反序列化实现，避免手写出错。

</details>

---

## 选型思考：为什么选 PostgreSQL，以及为什么选 `sqlx`？

云原生后端服务往往部署多副本，应用进程本身应当保持 **无状态（Stateless）** ，把数据持久化交给外部数据库。在 Rust 中操作 PostgreSQL，主流有三条路线：

| 库 | 编译期 SQL 校验 | 查询写法 | 原生异步支持 |
| :--- | :---: | :---: | :---: |
|`tokio-postgres` | 否（运行时才报错） | 原生 SQL | 是 |
|`diesel` | 是（靠 CLI 生成 schema 代码） | Rust DSL（查询构建器） | 否（同步为主） |
| **`sqlx`** | **是（编译期宏校验 SQL）** | **原生 SQL** | **是** |

选择 `sqlx` 的三个核心理由：
1. **编译期安全（越早发现错误越好）** ：在 Go 里用 GORM 或 `database/sql`，表名/列名拼错往往要等到运行时踩到分支才报错。`sqlx::query!` 在 `cargo build` 阶段就会连接数据库（或读取 `.sqlx/` 离线快照）校验 SQL 语法、列名与 Rust 参数类型——拼错一个字母， **编译直接不通过** 。
2. **原生 SQL 跨语言复用** ：省去学习 DSL 的成本，复杂查询也无需绕弯，在 MySQL/Go 里攒下的 SQL 功底 100% 复用。
3. **原生异步 I/O** ：引用原书一句极其传神的话——***“Threads are for working in parallel, async is for waiting in parallel.”*** 数据库查询本质是跨网络等待，选用原生异步的 `sqlx` 能让线程在等待 DB 返回时继续处理其他请求，也避免在异步运行时里误调阻塞 I/O 卡死调度器。

<details>
<summary>补充：为什么先选关系型数据库与 PostgreSQL？</summary>

原书给出了一条非常务实的经验法则： **当你还不确定未来全部的数据访问模式时，先用关系型数据库；只要没有极端超大规模诉求，直接选 PostgreSQL。** 过早押注专用 NoSQL 很容易在业务演化后把自己逼进死胡同，而 PostgreSQL 久经沙场、事务完备、云厂商支持广、本地用 Docker 拉起极方便，Rust 生态支持也很成熟。

</details>

---

## 数据库迁移、表约束与分层配置

我们用 `sqlx-cli` 管理表结构演进（`migrations/` 目录下的带时间戳 SQL 文件），并在库内自动维护 `_sqlx_migrations` 表记录执行历史。同时在 `src/configuration.rs` 中引入 `configuration/base.yaml` + `local.yaml` 分层配置，反序列化为强类型 `Settings` /`DatabaseSettings`。

注意 `src/main.rs` 创建连接池时用了 `PgPool::connect_lazy_with(...)`（懒连接）：启动时先构造池句柄、首次执行 SQL 时才建真实连接，避免容器刚起步、数据库还没完全就绪时进程直接崩溃（下一阶段容器化会体现它的好处）。

<details>
<summary>补充：首张表设计权衡（为什么用 UUID 做代理主键？）</summary>

打开 `migrations/20200823135036_create_subscriptions_table.sql`，里面有几个经典设计决定：
- **代理主键（`id uuid`）vs 自然主键（`email`）** ：选择无业务含义的随机 UUID 作为主键，避免未来业务允许用户改邮箱时牵一发动全身；
- **数据库约束作为最后一道防线** ：`NOT NULL`、`UNIQUE` 以及带时区的 `timestamptz` 能兜住应用层 Bug。`UNIQUE` 会引入额外的 B-tree 索引和写入开销，但对订阅系统来说这是完全值得的交易。

</details>

---

## 从 `PgConnection` 到 `PgPool`：一次由编译器主导的架构演进

这一步是原书第 3.9 节最精彩的设计推演，建议对照 `src/startup.rs` 和 `src/routes/subscriptions.rs` 一起看：

1. **为什么单条 `PgConnection` 传不进 `HttpServer::new`？**
   `actix-web` 会为每个 CPU 核心启动一个 worker，重复调用 `HttpServer::new` 里的闭包构造多份 `App`。闭包里捕获的值必须实现 `Clone`，而 `PgConnection` 背后是一条独占的 TCP 套接字，根本不能直接克隆。
2. **用 `web::Data`（底层 `Arc`）共享后，为什么执行 SQL 还是过不了编译？**
   `web::Data::new(...)` 把对象包进原子引用计数智能指针 `Arc<T>`：`.clone()` 只增加引用计数、不复制底层对象，并借助 `actix-web` 内部的 **TypeMap** 按类型自动注入给 handler。但如果里面装的是单个 `PgConnection`，`sqlx` 依然拒绝编译：`execute()` 需要 `&mut PgConnection`，而 `web::Data` 只给只读引用 `&T`！原因很深刻—— **同一条数据库连接不能同时并发执行两条 SQL** ，`sqlx` 借助 Rust「同一时刻只能有一个可变引用 `&mut`」的规则，在编译期彻底杜绝了单连接并发冲突。
3. **为什么不加 `Mutex`，而是换用 `PgPool`？**
   套一层锁会让整个服务同一时刻只能跑一条 SQL，高并发下立刻变单车道。而 **`&PgPool` 直接实现了 `Executor`** ：内部维护连接池，每次查询临时借出一条空闲连接，既绕开了单连接独占限制，也防止慢查询堵死全站请求。

---

## 检验「副作用」与测试隔离：数据库是巨大的全局变量

`POST /subscriptions` 返回 `200 OK` 并不能证明数据真的写进了表里——我们要验证接口的 **副作用（Side-effect）** 。由于目前没有公开的 `GET /subscriptions`（也不该为了测试暴露全部用户邮箱），我们在 `tests/api/subscriptions.rs` 中采取务实妥协：让 `TestApp` 同时携带 `address` 和 `db_pool`，直接查 **真实的 PostgreSQL** 断言记录落库。

但如果你把所有测试都连到同一个 `newsletter` 库，第一遍跑 `cargo test` 绿了， **第二遍立刻挂掉** ——第一次插入的 `ursula_le_guin@gmail.com` 留在库里，第二次触发 `UNIQUE` 约束直接报 `500`！

**数据库本质上是巨大的全局变量** ：只要测试之间共享状态，结果就会变成难以排查的玄学失败。因此打开 `tests/api/helpers.rs`，本仓库采用 **「为每个用例创建独立逻辑数据库」** 的隔离方案：每次 `spawn_app()` 用 `Uuid::new_v4()` 生成全新库名，通过 `without_db()` 连上 Postgres 实例执行 `CREATE DATABASE`，再通过 `sqlx::migrate!("./migrations")` 自动跑完所有迁移，实现并发测试彼此零污染。

<details>
<summary>补充：为什么不用「单用例事务回滚」？临时库越来越多怎么清理？</summary>

- **为什么不用单用例事务回滚** ：把整个测试包在一个 SQL 事务里、跑完回滚虽然最快，但只适合单元测试，很难用在黑盒集成测试里——因为应用在后台是从 `PgPool` 里自己借连接执行的，外部测试代码没法强行把应用劫持进同一个事务。
- **临时库怎么清理** ：不必在每个测试结束时手工 `DROP DATABASE`——这只是本地测试用的容器实例，跑了几百次后如果想彻底清空临时库，执行 `./scripts/init_db.sh reset`（或 `./scripts/init_db.sh clean`）就能瞬间还你一个全新容器。

</details>

---

## 本地验证与动手实践

```bash
# 1. 一键启动本地 PostgreSQL 15 容器并执行建库与迁移
#    （如已使用 docker compose up -d，则执行 SKIP_DOCKER=true ./scripts/init_db.sh）
./scripts/init_db.sh

# 2. 运行全部测试（每个用例自动创建隔离 UUID 数据库并校验落库）
cargo test

# 3. 离线模式下验证格式、静态检查与文档（无需连库）
cargo fmt --all -- --check
SQLX_OFFLINE=true cargo clippy --all-targets -- -D warnings
SQLX_OFFLINE=true RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --open
```

### 思考实验
1. **亲眼验证编译期 SQL 校验** ：把 `src/routes/subscriptions.rs` 里的 `INSERT INTO subscriptions` 故意少写一个 `s`（`subscription`），分别运行 `cargo check`（在线连库校验）与 `SQLX_OFFLINE=true cargo check`（读取 `.sqlx/` 离线快照校验），观察两种模式的报错信息有什么区别（实验完记得改回）。
2. **为什么 `web::Data::new(db_pool)` 要写在 `HttpServer::new(move || ...)` 外面？** 如果挪到闭包里面每次都 `web::Data::new(db_pool.clone())`，底层 `Arc` 和连接池共享会发生什么变化？

### 动手练习（建议在本地练习分支 `practice/stage-02` 完成）

#### 练习 1：用黑盒测试固化「重复邮箱订阅」的当前行为
`migrations/20200823135036_create_subscriptions_table.sql` 给 `email` 加了 `UNIQUE` 约束。请在 `tests/api/subscriptions.rs` 新增 `subscribe_returns_a_500_for_duplicate_email`，用同一份表单连续发两次 `POST /subscriptions`，断言第一次返回 `200`、第二次因唯一约束冲突返回 `500`（顺便留个疑问到 Stage 07：真实业务里重复订阅应该返回 `500` 吗？）。

<details>
<summary>参考骨架代码</summary>

```rust
#[tokio::test]
async fn subscribe_returns_a_500_for_duplicate_email() {
    let app = spawn_app().await;
    let client = reqwest::Client::new();
    let body = "name=le%20guin&email=ursula_le_guin%40gmail.com";

    let first = client
        .post(format!("{}/subscriptions", app.address))
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(body)
        .send()
        .await
        .expect("Failed to execute first request.");
    assert_eq!(200, first.status().as_u16());

    todo!("发送第二次相同请求并断言返回 500")
}
```

</details>

#### 练习 2：为 `TestApp` 抽出 `post_subscriptions` 复用方法
观察 `tests/api/subscriptions.rs`，每次发订阅请求都在重复写 `reqwest::Client::new().post(...)` 和 `Content-Type` 头。请在 `tests/api/helpers.rs` 中为 `TestApp` 新增 `pub async fn post_subscriptions(&self, body: String) -> reqwest::Response`（补上 `///` 文档注释），并将 `subscriptions.rs` 中的手写请求全部替换为 `app.post_subscriptions(body.into()).await`，最后跑通四件套验收。

<details>
<summary>延伸查阅：本阶段涉及的 Rust 语言项</summary>

涉及派生宏 `#[derive]`、`impl` 方法、`match` 模式匹配、`move` 闭包与 `Arc<T>` 并发共享时，可查阅《Programming Rust》（第 2 版）Ch.9 / Ch.10 / Ch.13 / Ch.14 / Ch.19 / Ch.21，或 [microsoft/RustTraining](https://github.com/microsoft/RustTraining) 的 `c-cpp-book`。

</details>
