# ArceOS 任务调度组件 axsched 分析与动态时间片轮转实验

**操作系统综合实验 · 答辩报告**　[投屏版 PDF](axsched-defense.pdf) · [答辩讲稿与现场演示](defense.md) · [实验源码](../src/round_robin.rs#L132) · [内核日志](../kernel/logs/dynamic.log)

## 1. 研究问题与完成情况

如果有八个任务同时到达，每个任务都先运行两个时钟节拍（tick），最后一个任务要等 14 tick 才能开始。把时间片缩短到 1 tick，它只需等待 7 tick。但只剩两个长任务时，过短的时间片又会让两个任务频繁交替。**能否用就绪任务数来决定本次运行多久？**

本实验在原有统一接口下新增动态时间片轮转调度器。它在每次分配新时间片时读取就绪队列长度。与固定 2 tick 的 RR 相比，混合负载的模拟平均首次响应时间缩短 **44%**，代价是切换从 20 次增至 25 次。在两个长任务的模拟中，切换次数减少 **31.6%**，平均首次响应时间增加 0.5 tick。两个结果来自不同负载。内核实验另外验证了动态时间片确实随运行过程变化。

| 目标 | 实际完成的工作 | 验收依据 |
| --- | --- | --- |
| 基础 · 分析调度组件 | 梳理 BaseScheduler 的七个方法，解释 FIFO 和 RR 的入队、出队和抢占行为 | 第 2 节及[接口定义](../src/lib.rs#L21) |
| 基础 · 复现原始示例与测试 | 单独编译上游版本，运行 README 的 10 任务 FIFO 示例和三种调度器的测试 | [原版 9 项单元测试和 1 项文档测试通过](baseline.txt) |
| 扩展 · 补充测试 | 新增 4 项单元测试和 1 项示例测试，验证时间片边界、重新入队及完整轨迹 | [实验版共 15 项通过](tests.txt) |
| 扩展 · 改进算法 | 实现 DynamicRRScheduler，保持原 FIFO、固定 RR 可独立运行 | 第 3 节及[核心代码](../src/round_robin.rs#L159-L205) |
| 扩展 · 比较性能 | 3 种策略运行 4 组相同输入，记录 12 条轨迹与指标，另测主动让出开销 | 第 4、5 节及[原始数据](results.csv) |
| 进一步验证 · 接入 ArceOS | 构建 3 个内核镜像，每个启动 3 次，记录时钟采样、线程切入与时间片 | 第 6 节及[九次运行摘要](../kernel/logs/repeats.txt) |

组件基线为 [axsched 0.3.1，提交 4d86c55](https://github.com/arceos-org/axsched/tree/4d86c55)，依赖 linked_list_r4l 0.3.0。组件测试与模拟在 Apple Silicon 的 macOS 主机完成，内核验证在 QEMU 中独立完成。

## 2. 统一接口及源码分析

[BaseScheduler](../src/lib.rs) 用关联类型 SchedItem 指定调度对象。FIFO 和 RR 都用 Arc 持有任务，任务内嵌链表节点，调度器维护就绪链表。库在非测试环境下使用 no_std 和 alloc。示例中的时间推进、任务完成和结果统计由外层程序负责。

| 操作 | [FIFO](../src/fifo.rs) | [固定 RR](../src/round_robin.rs) |
| --- | --- | --- |
| init | 无额外操作 | 无额外操作 |
| add_task / pick_next_task | 尾部加入，头部取出 | 同 FIFO |
| task_tick | 始终返回 false | 原子递减剩余时间片，递减前的值小于等于 1 时请求调度 |
| put_prev_task | 回到队尾 | 提前被抢占且仍有余量时回队首，其余情况重置时间片并回队尾 |
| remove_task | 按引用移除已入队的任务 | 同 FIFO |
| set_priority | 不支持，返回 false | 同 FIFO |

remove_task 的调用者须保证任务在该队列中。运行中的任务已出队，完成时直接结束，不能再对它调用 remove_task。task_tick 返回 true 只表示请求重新调度，是否切换由调用方决定。

```mermaid
flowchart TD
    A[按输入顺序入队] --> B{取到队首任务吗}
    B -->|否| Z[结束统计]
    B -->|是| C[执行一个 tick 并调用 task_tick]
    C --> D{任务完成吗}
    D -->|是| E[记录完成时刻]
    E --> B
    D -->|否| F{请求重新调度吗}
    F -->|否| C
    F -->|是| G[调用 put_prev_task 重新入队]
    G --> B
```

README 的示例让 10 个 FIFO 任务逐一主动让出 CPU，用断言核对顺序。[原测试](../src/tests.rs) 为 FIFO、RR 和 CFS 各生成顺序、让出、移除三项测试。顺序测试在每个 tick 后调用 put_prev_task(next, false)，不能单独证明 RR 的时间片到期逻辑。补充测试覆盖 FIFO 连续运行、RR 到期重置、动态 RR 提前抢占、主动让出、移除后重新计算和时间片下限。示例测试另行断言完整轨迹和指标总和。

## 3. 重点代码修改与设计依据

### 3.1 原有实现与本次贡献

| 改动位置 | 本次改动 | 设计理由 |
| --- | --- | --- |
| [src/lib.rs](../src/lib.rs#L15) | 导出 DynamicRRScheduler，沿用 BaseScheduler | 调用方能切换策略，统一接口保持不变 |
| [src/round_robin.rs](../src/round_robin.rs#L132-L205) | 包装已有 RRScheduler，增加 queued 计数器，改写时间片分配与回队逻辑 | 复用链表和逐 tick 倒计时，避免遍历队列 |
| [RRTask::time_slice](../src/round_robin.rs#L28-L31) | 将已有只读方法公开 | 让内核在切入线程时记录剩余时间片，外部无需修改计数器 |
| [src/tests.rs](../src/tests.rs#L89) | 为时钟驱动的调度路径补充断言 | 区分主动让出、提前抢占和时间片耗尽 |
| [examples/compare.rs](../examples/compare.rs#L14-L86) | 新增通用模拟器 simulate，三种策略共享一份执行与统计逻辑 | 固定到达时间、任务需求和计量方式，避免比较口径不同 |
| [kernel/arceos.patch](../kernel/arceos.patch) | 接入本地依赖，增加调度策略选择、观测点和三线程应用 | 保留可应用到指定上游提交的差异，便于复现实验 |

FIFO、固定 RR、CFS 和 BaseScheduler 均来自上游。固定 RR 的计时和队列算法保持原样，CFS 只参加原始回归测试。实验新增的调度决策集中在**什么时候分配新时间片、分配多少、什么时候保留余量**。

### 3.2 时间片计算

[DynamicRRScheduler](../src/round_robin.rs) 复用既有 RR 的任务、队列和计时逻辑。设 B 为目标轮转周期，n 为本次取出前的就绪任务数，包含即将运行的任务。每次取出需要新时间片的任务时，按下式计算。

```text
q = ceil(B / n)     B >= 1, n >= 1
B = 6
n       1   2   3   4   5   6   7   8
q       6   3   2   2   2   1   1   1
```

新加入、主动让出或时间片耗尽的任务用 0 标记待分配状态。提前被抢占的任务保留余量并回队首，防止重新分配完整时间片。入队时计数加一，成功移除或取出时减一。空队列直接返回 None。时间片计算和队列计数更新均为常数时间。向上取整和最小一个 tick 的限制意味着实际一轮可能超过 B。

### 3.3 为什么在取出时计算

假设 A、B、C 依次入队。如果一入队就按当时的队列长度计算，三个任务会分别拿到 6、3、2 tick，尽管第一次派发时它们都已就绪。将计算推迟到派发时，可以使用当时的队列长度。下面是 [pick_next_task 的实际实现](../src/round_robin.rs#L179-L187)。

```rust
fn pick_next_task(&mut self) -> Option<Self::SchedItem> {
    let next = self.rr.pick_next_task()?;
    if next.time_slice() <= 0 {
        let slice = B.div_ceil(self.queued);
        next.time_slice.store(slice as isize, Ordering::Release);
    }
    self.queued -= 1;
    Some(next)
}
```

这里有两个容易出错的顺序。第一，空队列经 `?` 提前返回，避免除零和计数下溢。第二，底层链表已弹出任务，外层 `queued` 仍保留弹出前的长度。先算后减，三个任务才能按 6/3 分到 2 tick。若提前减一，结果会变为 3 tick。

[put_prev_task](../src/round_robin.rs#L189-L196) 处理两种回队方式。例如 A 拿到 3 tick，只运行了 1 tick 就被外部抢占，回队首后还剩 2 tick。若 A 主动让出或已耗尽时间片，则清零并去队尾，下次重新计算。[对应测试](../src/tests.rs#L123-L147) 还验证了移除一个任务后，剩余任务可以获得完整预算。

## 4. 实验设计

[对比程序](../examples/compare.rs) 模拟单核 CPU。任务在时刻 0 按字母顺序到达，只有 CPU 计算，无阻塞、主动让出或切换耗时。每个字母对应运行一个 tick。固定 RR 取 q=2，动态 RR 取 B=6，使两者在三个任务时起始时间片一致。

| 负载 | 各任务 CPU 需求（tick） | 目的 |
| --- | --- | --- |
| demo | 6、4、2 | 手算核对调度过程 |
| pair | 20、20 | 观察少量长任务的切换频率 |
| mixed | 20、1、2、3、4、5、6、7 | 观察长任务排在短任务之前的影响 |
| equal | 8 个任务各 8 | 观察相同任务在高负载下的响应 |

周转时间为完成时刻减到达时刻，等待时间为周转时间减 CPU 需求，响应时间为首次运行时刻减到达时刻。三项均取任务算术平均，单位为 tick。切换次数只计相邻运行任务 ID 的变化，排除首次派发和同一任务再次获得 CPU。程序同时检查总运行时间等于需求之和、所有剩余需求归零。

## 5. 结果与分析

Rust 1.100.1，release 优化。[原版日志](baseline.txt) 记录 9 项单元测试和 1 项文档测试全部通过。[实验版日志](tests.txt) 记录 13 项单元测试、1 项文档测试和 1 项示例测试全部通过。

### 手算与程序核对

```text
时间       012345678901
FIFO       AAAAAABBBBCC
固定 RR    AABBCCAABBAA
动态 RR    AABBCCAAABBA
```

前 6 tick 两种 RR 都按 A、B、C 各运行 2 tick。C 完成后，A 还需 4 tick，B 还需 2 tick。固定 RR 在时刻 8 把 CPU 交给 B，动态 RR 让 A 连续运行 3 tick，直到时刻 9 才轮到 B。这一个 tick 的差异可以逐项复核。

| 策略 | A、B、C 首次运行时刻 | A、B、C 完成时刻 | A、B、C 等待时间 |
| --- | --- | --- | --- |
| FIFO | 0、6、10 | 6、10、12 | 0、6、10 |
| 固定 RR | 0、2、4 | 12、10、6 | 6、6、4 |
| 动态 RR | 0、2、4 | 12、11、6 | 6、7、4 |

固定 RR 中 A、B、C 分别在 12、10、6 完成，平均等待为 (6+6+4)/3 = 5.333 tick。动态 RR 在 C 完成后将时间片从 2 提到 3，导致 B 晚一个 tick 完成，平均等待增加 1/3 tick。两者首次运行时刻均为 0、2、4，平均响应相同。

### 四组负载

以下数据来自 [原始 CSV 与完整轨迹](results.csv)。

| 负载 | 策略 | 平均等待 | 平均周转 | 平均响应 | 切换次数 |
| --- | --- | ---: | ---: | ---: | ---: |
| demo | FIFO | 5.333 | 9.333 | 5.333 | 2 |
| demo | RR2 | 5.333 | 9.333 | 2.000 | 5 |
| demo | Dynamic6 | 5.667 | 9.667 | 2.000 | 5 |
| pair | FIFO | 10.000 | 30.000 | 10.000 | 1 |
| pair | RR2 | 19.000 | 39.000 | 1.000 | 19 |
| pair | Dynamic6 | 19.000 | 39.000 | 1.500 | 13 |
| mixed | FIFO | 24.500 | 30.500 | 24.500 | 7 |
| mixed | RR2 | 17.750 | 23.750 | 6.250 | 20 |
| mixed | Dynamic6 | 17.375 | 23.375 | 3.500 | 25 |
| equal | FIFO | 28.000 | 36.000 | 28.000 | 7 |
| equal | RR2 | 49.000 | 57.000 | 7.000 | 31 |
| equal | Dynamic6 | 52.500 | 60.500 | 3.500 | 63 |

- 两个长任务时，动态 RR 的时间片为 3。切换从 19 次降到 13 次，减少 31.6%，平均响应从 1 增至 1.5 tick。
- 混合负载下，动态 RR 先以一个 tick 轮转，平均响应从 6.25 降至 3.5 tick，缩短 44%。平均等待减少 0.375 tick，切换增加 5 次。
- 八个等长任务时，动态 RR 将平均响应从 7 降至 3.5 tick，但切换从 31 增至 63 次，平均等待也从 49 增至 52.5 tick。FIFO 在这组负载下平均等待最短，最后一个任务要到第 56 个 tick 才能开始。

### 主机开销

在 8 个常驻任务上重复“取出任务、主动让出、重新入队”，每组 50 万次，取 9 组每次操作耗时的中位数。[本次记录](yield.txt) 中 FIFO 为 5.22 ns，固定 RR 为 6.52 ns，动态 RR 为 4.33 ns。该测量只覆盖主动让出路径，不包含时钟中断、寄存器保存和恢复。纳秒级数据受编译器优化和主机负载影响，无法据此推断完整系统的吞吐量。

## 6. ArceOS 内核验证

在 QEMU 8.2.2 的 RISC-V virt 平台上启动 ArceOS 8d2e6f9，使用单核、128 MiB 内存、100 Hz 时钟和 Rust nightly-2025-05-20。将 axtask 的 axsched 依赖改为本地路径，分别构建 FIFO、固定 RR（q=2）和动态 RR（B=6）三个镜像。[复现步骤与源码补丁](../kernel/README.md) 随仓库提供。

### 6.1 从时钟中断到线程切换

1. [axtask 的策略选择](../kernel/arceos.patch#L63-L80) 在编译时绑定具体类型。动态版使用 `DynamicRRScheduler<TaskInner, 6>`。固定版仅在实验开关开启时把上游默认的 5 tick 改为 2 tick，以便和三任务起始时间片对齐。
2. 时钟中断触发 `on_timer_tick`，随后进入 [scheduler_timer_tick](../kernel/arceos.patch#L92-L103)。它记录当前线程，并由调度器的 `task_tick` 判断时间片是否用完。需要抢占时，内核设置待调度标记。
3. 内核允许抢占后，将原线程重新入队并调用 `pick_next_task`。在 [switch_to](../kernel/arceos.patch#L105-L119) 中跳过同一线程继续执行的情况，再记录目标线程和余量。两个观测点分别回答“谁正在运行”和“下一次切入时分到了多少时间”。

### 6.2 负载与观测结果

[实验应用](../kernel/arceos.patch#L140-L193) 的主线程创建 A、B、C 三个内核线程并等待结束。线程持续忙等，不主动让出 CPU，分别在自身累计被时钟中断采样 13、9、3 次后退出。计数由内核 scheduler_timer_tick 更新。在 switch_to 排除同一线程后记录切入的工作线程及其剩余时间片。所有输出均在 join 后打印，以减少串口操作对计时的干扰。

| 策略与串口日志 | 每个时钟 tick 采样到的工作线程 | 切入工作线程的顺序 | 对应时间片 |
| --- | --- | --- | --- |
| [FIFO](../kernel/logs/fifo.log) | `AAAAAAAAAAAAABBBBBBBBBCCC` | `ABC` | 无 |
| [固定 RR](../kernel/logs/rr.log) | `AABBCCAABBCAABBAABBAABAAA` | `ABCABCABABABAA` | `22222222222222` |
| [动态 RR](../kernel/logs/dynamic.log) | `AABBCCAABBCAABBAAABBBAAAA` | `ABCABCABABABA` | `2222222233333` |

以动态版为例，`dispatch` 和 `slices` 按位置一一对应。第 9 次切入的是 A，余量是 3 tick。采样序列中也出现了连续的 `AAA` 和 `BBB`。这两条记录相互印证。仅凭连续字母无法判断时间片，因为同一线程也可能耗尽时间片后立即再次被选中。

三个镜像各独立启动三次，九次均打印 LAB PASS 并关机。[三轮记录](../kernel/logs/repeats.txt) 中同一策略的三列轨迹一致。FIFO 下 A 连续运行 13 tick 才轮到 B。两种 RR 均在 A 尚未结束时切入 B、C，验证了时钟抢占。动态 RR 前八次切入工作线程时的时间片为 2，后五次为 3，表明动态分配在内核中实际生效。

日志仅列出 A、B、C，内核的回收线程等也可能进入就绪队列。因此 C 退出后时间片不一定立即变为 3，切入序列不能直接用作全系统上下文切换次数。本实验按时钟次数结束线程，验证单核调度行为，不能据此推断实际应用的吞吐量或多核性能。

## 7. 结论与局限

本实验完成了原有示例复现、调度接口分析、动态 RR 实现、对照实验和内核接入。适用场景取决于系统希望优先改善的指标。

当目标是改善多任务首次响应时，本次混合和等长负载都支持缩短时间片。任务数较少时，增大时间片能降低切换频率，但会推迟后续任务首次运行。动态 RR 并未在全部指标上优于固定 RR。四组输入均为同时到达的计算任务，尚未覆盖分批到达、I/O 阻塞和多核竞争。后续可增加固定时间片 1、3 的对照组，分离时间片取值与动态调整本身的影响。

## 8. 复现

在 axsched 根目录运行。前两个命令分别执行库与文档测试、示例断言。最后一个命令将模拟结果和主机计时分开保存。

```sh
cargo test --release
cargo test --release --example compare
cargo run --quiet --release --example compare > results.csv 2> yield.txt
```

已构建镜像时运行 `bash kernel/run.sh`，首次构建见[内核实验说明](../kernel/README.md)。也可用 `python3 kernel/check.py` 离线检查已存档的日志。离线检查不启动虚拟机。
