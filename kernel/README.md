# 在 ArceOS 中复现调度实验

使用 [ArceOS 8d2e6f9](https://github.com/arceos-org/arceos/commit/8d2e6f97efc4a67359b99db5e519a55b7067b524) 和本仓库相邻放置。如果 arceos-lab 已应用补丁并构建镜像，可直接执行运行命令。

在新环境中，从 axsched 根目录执行一次以下命令。需要 Git、Rustup、Python 3、Bash 和 qemu-system-riscv64。

```sh
git clone https://github.com/arceos-org/arceos.git ../arceos-lab
git -C ../arceos-lab checkout --detach 8d2e6f97efc4a67359b99db5e519a55b7067b524
git -C ../arceos-lab apply ../axsched/kernel/arceos.patch
rustup toolchain install nightly-2025-05-20 --profile minimal --target riscv64gc-unknown-none-elf --component llvm-tools
bash kernel/build.sh
```

构建脚本使用上游锁定的平台配置与 defconfig 合并生成单核配置。三个镜像在 ../arceos-lab/target 下。运行脚本优先使用本机 QEMU，在本课程的 Mac 环境中通过相邻的 ucore-env 调用已启动的 Lima 虚拟机内的 QEMU。虚拟机内的镜像仅保存在临时文件中。

```sh
bash kernel/run.sh
```

运行结果写入 ../arceos-lab/target 下的 fifo.log、rr.log 和 dynamic.log。脚本检查调度器名称、三个线程的 tick 总数、调度顺序与时间片变化。单独核对仓库保存的[串口日志](logs/)可执行以下命令。

```sh
python3 kernel/check.py
```

[补丁](arceos.patch) 含实验应用、axtask 的特性开关、单核观测代码和本地依赖配置。lab-trace 的缓冲区只用于本次短任务，容量 64 项。扩大负载前应调整容量。固定 RR 在实验中使用 2 tick，未启用 lab-trace 时保留上游默认的 5 tick。
