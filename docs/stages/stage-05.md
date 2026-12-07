# Stage 05：类型驱动设计（DDD 值对象）与单元测试 / 属性测试

> 分支：`stage-05-domain-and-property-testing` ｜ 增量对比：`git diff stage-04-telemetry-and-logging..stage-05-domain-and-property-testing`

---

## 为什么现有的输入校验远远不够？

截至 Stage 04，只要表单里带了 `name` 和 `email` 两个键，哪怕攻击者或误操作的用户提交的是 `name=&email=not-an-email`，或者塞入一段长达几兆字节的恶意字符串、带尖括号的 XSS 载荷，服务都会照单全收写进数据库。

最直觉的修法是在 `subscribe()` 开头写一个 `is_valid_name(&form.name)` 函数。但在真实业务演进中，这种 **「裸 `String` + 到处手动调校验函数」** 的做法藏着一个经典隐患：一旦未来新增了「导入订阅者」「修改用户资料」等其他入口，大家都要复用 `insert_subscriber(email: &str, name: &str)`，总有一天会有人忘记先调校验函数，脏数据就悄悄绕过了防线。

本阶段引入 Rust 与函数式工程中极具影响力的设计哲学—— **Parse, don't validate（解析而非校验）** ，用编译器替我们守住数据合法性边界。

---

## Parse, don't validate：把业务不变量编码进类型系统

打开新建立的领域层目录 `src/domain/`（包含 `subscriber_name.rs`、`subscriber_email.rs` 与 `new_subscriber.rs`），核心设计只有三步：

1. **Newtype 包装 + 私有内部字段** ：定义 `pub struct SubscriberName(String);` 与 `pub struct SubscriberEmail(String);`。注意里面的 `String` 没有 `pub`——这意味着模块外部 **绝对无法** 直接写 `SubscriberName("".to_string())`，想要拿到一个 `SubscriberName` 实例，唯一的合法入口就是调用 `SubscriberName::parse(s)`。
2. **在系统边界一次性解析** ：打开 `src/routes/subscriptions.rs`，我们为 `NewSubscriber` 实现了 `TryFrom<FormData>`。请求一进入 `subscribe()`，就立即把原始字符串表单解析成强类型的 `NewSubscriber`；只要任意字段不合规，`let ... else` 直接提前返回 `400 Bad Request`，根本不碰数据库。
3. **核心逻辑只接受强类型** ：把 `insert_subscriber` 的签名改为只接收 `&NewSubscriber`。从此以后， **谁想绕过校验把脏字符串塞进数据库，代码连编译都过不了** 。而在需要传给 SQL 参数的地方，通过实现标准库的 `AsRef<str>` 暴露只读借用 `&str`，既方便使用，又绝不交出可变修改权。

<details>
<summary>补充：这与 DDD（领域驱动设计）中的「值对象」是什么关系？</summary>

这种「把校验规则封装进不可变强类型、从构造起就保证合法」的做法，正是 DDD 中 **值对象（Value Object）** 最落地的实战形态。

需要说明与完整 DDD 架构的边界：本仓库侧重单体服务的务实演进，此处只落地了 DDD 最立竿见影的战术模块—— **值对象与领域不变量封装** ，并未为了形式硬套完整的「应用层 / 领域层 / 基础设施层 / 仓储接口 / 聚合根」四层目录（如 Go `kratos` 中的分层实践）。学习 DDD 理论时，可以把本阶段的 `src/domain/` 视作领域层值对象的最小切口来对照理解。

</details>

---

## 姓名长度限制的隐藏坑：字节、标量值与 Unicode 字素簇

产品要求「订阅者姓名不能超过 256 个字符」。在 `src/domain/subscriber_name.rs` 中，你可能会疑惑为什么不直接写 `s.len() > 256`，而是引入了 `unicode-segmentation` crate 的 `s.graphemes(true).count() > 256`？

在 UTF-8 字符串世界里，「长度」其实有三种截然不同的含义：
- **`s.len()`（UTF-8 字节数）** ：一个汉字占 3 字节，256 字节只够装 85 个汉字；
- **`s.chars().count()`（Unicode 标量值个数）** ：某些视觉上的单个字符（如带组合音标的 `a̐`，或组合 Emoji）底层由多个 `char` 拼成；
- **`s.graphemes(true).count()`（扩展字素簇，Grapheme Cluster）** ：这才是人类肉眼感知的「一个字」。

打开 `subscriber_name.rs` 的测试 `a_256_grapheme_long_name_is_valid`，用例特意用 `"a̐".repeat(256)` 来验证——它有 512 个 `char`、768 个字节，但肉眼看就是 256 个字符，理应合法。

---

## 单元测试、属性测试与集成测试如何分工？

有了独立的领域层之后，测试策略也可以按 **测试金字塔** 清晰分层，不再把所有校验细节都堆到慢速的黑盒集成测试里：

1. **毫秒级单元测试（`src/domain/subscriber_name.rs`）** ：不启 HTTP 服务、不连 PostgreSQL，直接针对私有边界狂测（空串、纯空白、256/257 字素簇、9 个禁用特殊字符）。
2. **属性测试（Property-Based Testing，`src/domain/subscriber_email.rs`）** ：邮箱格式校验委托给成熟的 `validator` crate，但手写 3 个正常邮箱样例总有盲区。本阶段引入 `quickcheck` + `fake`：我们只声明一条 **不变量（Property）** ——「任意符合标准的随机邮箱都应被 `SubscriberEmail::parse` 接受」，由框架自动生成 100 组随机样本进行轰炸式验证。
3. **黑盒集成测试（`tests/api/subscriptions.rs`）** ：只需新增一条表格驱动测试 `subscribe_returns_a_400_when_fields_are_present_but_invalid`，验证「端到端 HTTP 链路确实把领域解析错误映射成了 `400`」，不必在慢速集成测试里把 9 个特殊符号全重测一遍。

<details>
<summary>补充：如何读懂 <code>quickcheck</code> 属性测试夹具与 <code>let ... else</code> 语法？</summary>

- **`#[quickcheck_macros::quickcheck]` + `impl Arbitrary`** ：在 `src/domain/subscriber_email.rs` 中，`ValidEmailFixture(pub String)` 实现了 `quickcheck::Arbitrary`，告诉测试框架如何用 `quickcheck` 提供的随机种子（`StdRng::seed_from_u64(u64::arbitrary(g))`）搭配 `fake::faker::internet::en::SafeEmail` 生成合法随机邮箱。测试函数返回 `bool` 表示该样本是否满足不变量；如果某组样本失败，`quickcheck` 还会尝试自动缩减（shrink）到最小反例。
- **`let Ok(new_subscriber) = form.0.try_into() else { return ...; };`** ：Rust 的 `let ... else` 语法，匹配成功时把解包后的值直接绑定到外层作用域，失败时走 `else` 分支提前返回——比嵌套 `match` 更扁平，非常接近 Go 的提前 `return` 风格。

</details>

---

## 本地验证与动手实践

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
1. **封装边界验证** ：如果在 `src/routes/subscriptions.rs` 中尝试直接写 `let bad = SubscriberName("".to_string());`（绕过 `parse`），能否编译通过？为什么 `src/domain/subscriber_name.rs` 内部的 `Self(s)` 可以，而 `routes` 模块不行？
2. **测试金字塔权衡** ：既然 `SubscriberName` 已经写了 6 个单元测试，为什么还要在 `tests/api/subscriptions.rs` 里再写 `subscribe_returns_a_400_when_fields_are_present_but_invalid`？如果删掉这条集成测试，可能会漏掉哪类线上 Bug？

### 动手练习（建议在本地练习分支 `practice/stage-05` 完成）

#### 练习 1：TDD 方式为 `SubscriberName` 新增校验规则
假设产品新需求规定「订阅者姓名中不能包含 `@` 符号（防止用户把邮箱误填进姓名栏）」。请严格按 **先写失败测试（红灯）→ 再改实现让测试变绿** 的 TDD 顺序修改 `src/domain/subscriber_name.rs`：
1. 先在 `mod tests` 新增 `name_containing_at_symbol_is_rejected`，运行 `cargo test --lib domain` 确认它先失败；
2. 在 `SubscriberName::parse` 的 `forbidden_characters` 中加入 `'@'`，并同步更新 `///` 文档注释；
3. 再次运行 `cargo test --lib domain` 确认全绿。

<details>
<summary>练习 1 参考骨架代码</summary>

```rust
#[test]
fn name_containing_at_symbol_is_rejected() {
    let name = "ursula@gmail.com".to_string();
    // 提示：使用 claims::assert_err! 断言解析失败
    todo!("断言包含 '@' 的姓名被拒绝")
}
```

</details>

#### 练习 2：为 `SubscriberName` 编写 `quickcheck` 属性测试
参照 `src/domain/subscriber_email.rs` 的写法，在 `src/domain/subscriber_name.rs` 的 `mod tests` 中定义 `ValidNameFixture(pub String)`，使用 `fake::faker::name::en::Name()` 搭配 `StdRng::seed_from_u64(...)` 生成随机姓名，并编写 `#[quickcheck_macros::quickcheck]` 测试验证随机姓名都能被 `SubscriberName::parse` 接受（注意观察实测中是否会随机撞到禁用字符！），最后跑通四件套验收。

<details>
<summary>练习 2 参考骨架代码</summary>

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

</details>

<details>
<summary>延伸查阅：本阶段涉及的 Rust 语言项</summary>

涉及 Newtype 元组结构体、`AsRef<str>` 轻量转换 Trait、`let ... else` 语法与属性测试时，可查阅《Programming Rust》（第 2 版）Ch.9 / Ch.10 / Ch.13，或 [microsoft/RustTraining](https://github.com/microsoft/RustTraining) 的 `rust-patterns-book`、`type-driven-correctness-book` 与 `engineering-book`。

</details>
