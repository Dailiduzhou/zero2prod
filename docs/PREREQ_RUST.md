# Rust 零基础切入热身清单（进入 Stage 01 前必看）

本仓库坚持「**以真实工程带语法、拒绝填鸭式教材**」，但如果你此前只写过 Go / C / Python、**完全没有接触过 Rust**，直接切进 `stage-01` 仍可能被所有权和基本语法卡住。

建议在开始 `stage-01-web-skeleton` 之前，先花 **2–3 天**完成以下最小语法热身，达到**能顺畅读懂并改写 50 行以内的基础 Rust 代码**即可切入项目，切忌试图一口气背完整本语法书。

---

## 1. 必过自检清单（面向有 Go 基础的同学）

| 序号 | 必须掌握的最小语法点 | Go 直观类比 | 推荐速查资料 |
| :---: | :--- | :--- | :--- |
| 1 | 工具链与 Cargo 基本工作流：`cargo check / build / run / test / fmt / clippy / doc` | `go build / test / fmt` + `go.mod` | [docs/SETUP_CN.md](SETUP_CN.md) |
| 2 | 变量默认不可变（`let` vs `let mut`）、所有权（Move）与借用（`&T` / `&mut T`）直觉 | 值拷贝 vs 指针传递，但在编译期强制“同一时刻要么多读、要么单写” | 《Programming Rust》Ch.4–5<br>`microsoft/RustTraining` (`c-cpp-book`) |
| 3 | `String`（堆上拥有所有权）与 `&str`（只读字符串切片）的区别与常见转换（`.as_str()` / `.to_string()` / `.into()`） | Go 只有不可变 `string`；Rust 显式区分“拥有者”和“借用视图” | 《Programming Rust》Ch.17 |
| 4 | 结构体 `struct`、方法块 `impl`、`&self` 与模块可见性（`mod` / `pub` / `use`） | `struct` + 方法接收者 `func (s *S)`；首字母大写导出 vs 显式 `pub` | 《Programming Rust》Ch.8–9 |
| 5 | 枚举 `enum`、`match` 模式匹配、`Option<T>`、`Result<T, E>` 与 `?` 错误传播 | 替代 `nil` 与 `if err != nil { return err }` | 《Programming Rust》Ch.7, Ch.10 |
| 6 | 基础 Trait 直觉与常用派生宏 `#[derive(Debug, Clone, PartialEq)]` | 类似 Go `interface`，但需显式 `impl Trait for Type` | 《Programming Rust》Ch.11, Ch.13 |

---

## 2. 现在「不需要」提前啃完的内容

以下概念会在后续阶段结合具体工程场景自然出现，**切入 Stage 01 前无需提前深挖**，以免劝退：

- 复杂生命周期标注与高阶生命周期边界（`for<'a>`）→ 留到 Stage 04 / Stage 06
- `Future` / `Pin` / `Poll` 异步状态机底层原理 → 留到 Stage 08–10
- 智能指针全家桶（`RefCell`、`Rc`、`Mutex`、`RwLock`）与 `unsafe` → 项目前期几乎不用
- 手写声明宏（`macro_rules!`）或过程宏 → 只需会调用 `#[derive(...)]` 与 `sqlx::query!` 即可

---

## 3. 5 分钟自测：你能直接进 Stage 01 了吗？

试着心算下面这段 20 行代码的含义——如果你能看懂每一行在做什么，就已经完全具备切入 **`stage-01-web-skeleton`** 的条件：

```rust
struct Config {
    host: String,
    port: u16,
}

impl Config {
    fn address(&self) -> String {
        format!("{}:{}", self.host, self.port)
    }
}

fn parse_port(raw: &str) -> Result<u16, std::num::ParseIntError> {
    let port: u16 = raw.parse()?;
    Ok(port)
}

fn main() {
    let cfg = Config { host: "127.0.0.1".to_string(), port: parse_port("8000").unwrap() };
    println!("Listening on {}", cfg.address());
}
```

- ✅ **能读懂上述 `struct`/`impl`/`&self`/`&str`/`Result`/`?`** → 立即开始阅读 [docs/stages/stage-01.md](stages/stage-01.md)！
- ⏳ **还有 2 处以上感到陌生** → 先刷完 [microsoft/RustTraining](https://github.com/microsoft/RustTraining) 的 `c-cpp-book` 基础章节，或配合 [Rustlings](https://github.com/rust-lang/rustlings) 练完前 6 组基础题再回来，事半功倍。
