# Stage 05：类型驱动设计（DDD 值对象）与单元测试/属性测试

> **所属分支**：`stage-05-domain-and-property-testing`  
> **对应学习内容**：封装解耦、单元测试与属性测试、DDD 领域模型与值对象（建议在学完面向接口/解耦与基础测试后阅读，也可作为学习 DDD 理论前的实战对照）  
> **对比上一阶段变动**：`git diff stage-04-telemetry-and-logging..stage-05-domain-and-property-testing`

---

## 1. 当前阶段现状与新增实现

在 Stage 04 之前，只要表单里带了 `name` 和 `email` 两个键，哪怕提交的是 `name=&email=not-an-email`，服务也会照单全收塞进数据库。本阶段通过引入**领域层（`src/domain/`）**彻底解决输入校验问题，并建立完整的**单元测试 + 属性测试**体系：

- **强类型领域值对象**：新增 `SubscriberName`、`SubscriberEmail` 与 `NewSubscriber`，内部字段全部私有，唯一构造入口是 `parse()`。
- **边界解析拦截**：在 `POST /subscriptions` 入口处通过 `TryFrom<FormData>` 解析为 `NewSubscriber`，非法输入直接返回 `400 Bad Request`，绝不进入数据库层。
- **单元测试与属性测试并进**：在 `subscriber_name.rs` 编写 6 个边界单元测试；在 `subscriber_email.rs` 引入 `quickcheck` + `fake` **属性测试（Property-Based Testing）**，自动生成上百组随机合法邮箱验证解析器。
- **补充黑盒异常测试**：在 `tests/api/subscriptions.rs` 新增「字段存在但内容非法返回 400」的表格驱动集成测试。

### 本阶段新增 / 核心修改文件

| 文件 | 变更类型 | 职责 |
| :--- | :---: | :--- |
| [src/domain/mod.rs](../../src/domain/mod.rs) | 新增 | 领域模块入口，统一重导出三大领域类型 |
| [src/domain/subscriber_name.rs](../../src/domain/subscriber_name.rs) | 新增 | `SubscriberName` 值对象（空白/256 字素簇/禁用字符校验）+ 6 个单元测试 |
| [src/domain/subscriber_email.rs](../../src/domain/subscriber_email.rs) | 新增 | `SubscriberEmail` 值对象（`validator` 校验）+ 单元测试 + `quickcheck` 属性测试 |
| [src/domain/new_subscriber.rs](../../src/domain/new_subscriber.rs) | 新增 | `NewSubscriber` 强类型组合模型 |
| [src/routes/subscriptions.rs](../../src/routes/subscriptions.rs) | 修改 | 实现 `TryFrom<FormData> for NewSubscriber`，`insert_subscriber` 改为只接受 `&NewSubscriber` |
| [tests/api/subscriptions.rs](../../tests/api/subscriptions.rs) | 修改 | 新增非法字段内容返回 `400` 的黑盒集成测试 |

---

## 2. 核心工程、测试与文档设计

### ① Parse, don't validate（解析而非校验）与 DDD 值对象
- **常见痛点（Go 业务开发对照）**：在 Go 项目中我们常用裸 `string` 承载姓名和邮箱，在 Controller 调一次 `validate(email)` 校验。一旦业务变复杂、多处入口复用 `insert_subscriber(email string)`，很容易有人忘记先调校验函数，脏数据就悄悄入库了。
- **类型驱动解法**：`SubscriberEmail(String)` 的内部字段私有，想拿到它**必须经过 `parse()`**。`insert_subscriber` 的参数类型直接写成 `&NewSubscriber`——**谁想绕过校验传脏字符串，编译器直接拒绝编译**。这正是 DDD 中「值对象（Value Object）」与充血模型最落地的体现。
- **与完整 DDD 架构的边界**：本仓库侧重单体服务的务实演进，此处落地的是 DDD 最立竿见影的战术模块——**值对象与领域不变量封装**，并未为了形式硬套完整的「应用层 / 领域层 / 基础设施层 / 仓储接口（Repository） / 聚合根」四层目录（如 Go `kratos` 中的分层实践）。学习 DDD 理论时，可以把本阶段的 `src/domain/` 视作**领域层值对象的最小切口**来对照理解。

### ② 单元测试、属性测试与集成测试如何分工？
- **单元测试（`src/domain/*.rs`）**：不启 HTTP 服务、不连数据库，毫秒级测尽各种边界输入（空串、256/257 字素簇、9 个特殊符号）。
- **属性测试（`quickcheck` + `fake`）**：手写 3 个正常邮箱样例总有盲区；属性测试声明一条不变量（「任意符合标准的邮箱都应被 `parse` 接受」），由框架自动随机生成 100 组样本狂测，大幅提升覆盖信心。
- **黑盒集成测试（`tests/api/subscriptions.rs`）**：只验证端到端 HTTP 行为（非法内容确实返回 `400`），不必在慢速集成测试里把 9 个特殊符号全测一遍。

### ③ Unicode 字素簇（Grapheme）的工程细节
- Rust 的 `String::len()` 返回的是 **UTF-8 字节数**（一个中文占 3 字节），`.chars().count()` 返回的是标量值个数（带组合音标的 `a̐` 占 2 个 `char`）；而用户肉眼感知的“一个字”叫 **字素簇（grapheme）**，`unicode-segmentation` 的 `.graphemes(true).count()` 才符合真实业务长度限制。

---

## 3. 阅读无障碍：本阶段关键 Rust 语言项

| 出现的写法 | 读代码时怎么理解（够用版） | 自行深入查阅 |
| :--- | :--- | :--- |
| `pub struct SubscriberName(String);` | **Newtype 模式**（单字段元组结构体）：零运行时开销，但编译器视其为全新类型；由于内部 `String` 没加 `pub`，模块外无法绕过 `parse()` 构造 | 《Programming Rust》Ch.9<br>`microsoft/RustTraining` (`rust-patterns-book`, `type-driven-correctness-book`) |
| `impl AsRef<str> for SubscriberName` | 标准库轻量转换 Trait：允许只读借用内部的 `&str`（给 SQL 参数用），但依然不暴露可变修改权，守住不可变不变量 | 《Programming Rust》Ch.13<br>`microsoft/RustTraining` (`c-cpp-book`) |
| `let Ok(new_subscriber) = form.0.try_into() else { return ...; };` | `let ... else` 语法：匹配成功就把值绑定到外层作用域，失败就走 `else` 提前返回（比嵌套 `match` 更扁平，很像 Go 的提前 return 风格） | 《Programming Rust》Ch.10<br>Rust 官方参考 `let-else` |
| `#[quickcheck_macros::quickcheck]` + `impl Arbitrary` | 属性测试入口：`Arbitrary` 告诉测试框架如何随机生成测试样本，测试函数返回 `bool` 表示该样本是否满足断言 | `quickcheck` & `fake` 文档<br>`microsoft/RustTraining` (`engineering-book`) |

---

## 4. 本地验证与小练习

```bash
# 运行全部单元测试（含 quickcheck 随机属性测试）与集成测试
cargo test

# 仅运行领域层毫秒级单元测试（无需启动数据库）
cargo test --lib domain

# 离线检查格式、Clippy 与 Rustdoc
cargo fmt --all -- --check
SQLX_OFFLINE=true cargo clippy --all-targets -- -D warnings
SQLX_OFFLINE=true RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --open
```

### 思考题
1. **封装边界验证**：如果在 [src/routes/subscriptions.rs](../../src/routes/subscriptions.rs) 中尝试直接写 `let bad = SubscriberName("".to_string());`（不走 `parse`），能否编译通过？为什么 `src/domain/subscriber_name.rs` 内部的 `Self(s)` 可以，而 `routes` 模块不行？
2. **测试金字塔权衡**：既然 `SubscriberName` 已经写了 6 个单元测试，为什么我们还要在 [tests/api/subscriptions.rs](../../tests/api/subscriptions.rs) 里再写 `subscribe_returns_a_400_when_fields_are_present_but_invalid`？如果删掉这条集成测试，可能会漏掉哪类线上 Bug？

---

### 动手练习（建议在本地练习分支 `practice/stage-05` 完成）

#### 练习 1：TDD 方式为 `SubscriberName` 新增校验规则（训练测试驱动开发意识）

- **任务目标**：假设产品新需求规定「订阅者姓名中不能包含 `@` 符号（防止用户把邮箱误填进姓名栏）」。请严格按 **先写失败测试 → 再改实现让测试变绿** 的 TDD 顺序完成改造。
- **需修改文件**：[src/domain/subscriber_name.rs](../../src/domain/subscriber_name.rs)
- **修改要求**：
  1. 先在 `mod tests` 中新增测试 `name_containing_at_symbol_is_rejected`，运行 `cargo test --lib domain` 亲眼确认它**先失败（红灯）**。
  2. 更新 `SubscriberName::parse` 中的 `forbidden_characters` 数组加入 `'@'`，并同步更新 `parse` 的 `///` 文档注释。
  3. 再次运行 `cargo test --lib domain` 确认变为**全绿**。
- **参考骨架代码**（追加到 `src/domain/subscriber_name.rs` 的 `mod tests` 中）：
  ```rust
  #[test]
  fn name_containing_at_symbol_is_rejected() {
      let name = "ursula@gmail.com".to_string();
      // 提示：使用 claims::assert_err! 断言解析失败
      todo!("断言包含 '@' 的姓名被拒绝")
  }
  ```

#### 练习 2：为 `SubscriberName` 也编写 `quickcheck` 属性测试（掌握属性测试）

- **任务目标**：参照 [src/domain/subscriber_email.rs](../../src/domain/subscriber_email.rs) 的写法，给 `SubscriberName` 补上一个基于 `quickcheck` + `fake` 的属性测试，验证随机生成的真实姓名都能被正确解析。
- **需修改文件**：[src/domain/subscriber_name.rs](../../src/domain/subscriber_name.rs)
- **修改要求**：
  1. 在 `mod tests` 中定义 `ValidNameFixture(pub String)` 并实现 `quickcheck::Arbitrary`。
  2. 使用 `fake::faker::name::en::Name()` 搭配 `StdRng::seed_from_u64(...)` 生成随机姓名（注意过滤极少数可能包含禁用符号的特殊名字，或观察实测结果！）。
  3. 编写 `#[quickcheck_macros::quickcheck]` 测试函数验证 `SubscriberName::parse(valid_name.0).is_ok()`。
- **参考骨架代码**（追加到 `src/domain/subscriber_name.rs` 的 `mod tests` 中）：
  ```rust
  #[derive(Debug, Clone)]
  struct ValidNameFixture(pub String);

  impl quickcheck::Arbitrary for ValidNameFixture {
      fn arbitrary(g: &mut quickcheck::Gen) -> Self {
          use fake::faker::name::en::Name;
          use fake::Fake;
          use rand::rngs::StdRng;
          use rand::SeedableRng;

          let mut rng = StdRng::seed_from_u64(u64::arbitrary(g));
          let name: String = Name().fake_with_rng(&mut rng);
          Self(name)
      }
  }

  #[quickcheck_macros::quickcheck]
  fn valid_names_are_parsed_successfully(valid_name: ValidNameFixture) -> bool {
      todo!("调用 SubscriberName::parse 并返回是否解析成功")
  }
  ```

- **验收标准**：
  ```bash
  cargo fmt --all -- --check
  SQLX_OFFLINE=true cargo clippy --all-targets -- -D warnings
  cargo test
  SQLX_OFFLINE=true RUSTDOCFLAGS="-D warnings" cargo doc --no-deps
  ```
