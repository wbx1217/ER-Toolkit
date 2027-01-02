# 敌情面板受伤倍率

适用游戏 2.7.2.0。[正式实现](../hook/src/target.rs)按采样合并 NPC 基础倍率与当前有效效果。四种物理和四种元素是估算值，不能据此推断某一击的最终扣血。按名称映射参数，避免两张表字段顺序不同或重复乘入基础值。

## 已有证据

- 原生受击路径只取当前物理类型和四种元素，另受命中部位、分组效果等影响。未确认敌人存在随时可读的完整八项缓存。正式版不调用研究中的内部函数。
- 一次观测中，突刺倍率依次为 0.65、0.845、1.014、0.78、0.65，对应效果 31 和 52 的进入、叠加、退出。状态分类 110 和 434 与效果 ID 不同。全属性 ×1.2 不能单独证明冻伤。
- 样本内 4010、4600、4601 的火倍率为 0.90、雷倍率为 1.10。不要把未观测天气推断成同一结果。
- 4655 条记录排除 HP 为零的 208 条，剩 4447 条、41 段、8 个 NPC 参数 ID。诊断遍历和合并耗时中位数 2 µs、P95 为 3 µs，仅覆盖采样的一部分。出现过节点数量不变而效果已替换，不能只按数量缓存。
- 离线模拟每条路径对照 35576 项，绝对误差未超过 0.00001。仅重建已记录的非中性效果，缺少部位组、节点标志及额外修正。不能据此证明实际伤害或实机性能。

## 复核

在仓库根目录执行。示例使用 [damage_study](../hook/examples/damage_study.rs)，另有[关键帧](test-fixtures/hud-study-transitions.tsv)和[倍率样本](test-fixtures/hud-rates.tsv)。

~~~powershell
cargo test --locked --manifest-path hook/Cargo.toml --example damage_study
node scripts/analyze-hud-study.cjs --test
~~~

完整回放时将 `$trace` 指向同版本采集的 TSV。已有样本在本机 `D:\workspace\ER-Toolkit-archive\2027-01-02\files\target\hud-live.tsv`。

~~~powershell
cargo run --locked --manifest-path hook/Cargo.toml --example damage_study -- "$trace"
node scripts/analyze-hud-study.cjs "$trace"
~~~

新增采样仅用隔离的 `hud-study` 构建，不能覆盖正式 DLL。检查过图、换目标、效果到期和同数量替换。排除截断、丢样、死亡与跨段比较。进一步验证须记录同帧命中上下文，并与独立观测比对。
