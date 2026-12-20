# axsched

**操作系统综合实验** · [投屏版 PDF](docs/axsched-defense.pdf) · [答辩报告](docs/report.md) · [五分钟讲稿与常见问题](docs/defense.md) · [内核复现](kernel/README.md)

本仓库在 ArceOS 原有调度器基础上新增 [DynamicRRScheduler](src/round_robin.rs#L132)，按就绪任务数调整时间片。三种策略均已在单核 RISC-V QEMU 中运行。[查看三轮结果](kernel/logs/repeats.txt)

[![Crates.io](https://img.shields.io/crates/v/axsched)](https://crates.io/crates/axsched)
[![Docs.rs](https://docs.rs/axsched/badge.svg)](https://docs.rs/axsched)
[![CI](https://github.com/arceos-org/axsched/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/arceos-org/axsched/actions/workflows/ci.yml)

Various scheduler algorithms in a unified interface.

Currently supported algorithms:

- [`FifoScheduler`]: FIFO (First-In-First-Out) scheduler (cooperative).
- [`RRScheduler`]: Round-robin scheduler (preemptive).
- [`CFScheduler`]: Completely Fair Scheduler (preemptive).

[`FifoScheduler`]: https://docs.rs/axsched/latest/axsched/struct.FifoScheduler.html
[`RRScheduler`]: https://docs.rs/axsched/latest/axsched/struct.RRScheduler.html
[`CFScheduler`]: https://docs.rs/axsched/latest/axsched/struct.CFScheduler.html

## Example

```rust
use std::sync::Arc;
use axsched::{FifoScheduler, FifoTask, BaseScheduler};

let mut scheduler = FifoScheduler::new();
scheduler.init();

for i in 0..10 {
    let task = FifoTask::new(i);
    scheduler.add_task(Arc::new(task));
}

for i in 0..10 {
    let next = scheduler.pick_next_task().unwrap();
    let task_id = *next.inner();
    println!("Task {task_id} is running...");
    assert_eq!(task_id, i);
    scheduler.put_prev_task(next, false);
}
```

## 调度实验

[实验报告与运行结果](docs/report.md) 包含 FIFO、固定 RR 和动态 RR 的对比。
在仓库根目录运行以下命令即可复现测试与实验。

```sh
cargo test --release
cargo test --release --example compare
cargo run --release --example compare
```

[ArceOS 内核验证与 QEMU 复现步骤](kernel/README.md)
