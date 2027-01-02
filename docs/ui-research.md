# 界面设计依据

仅用于解释设计取舍。当前要求见[界面规范](ui-system-spec.md)，原型和历史截图不用于回退已确认的行为。

| 问题 | 取舍 | 对照资料 |
| --- | --- | --- |
| 标题栏如何容纳搜索 | 搜索保持居中，保留系统窗口操作和拖动区域 | [Windows 标题栏](https://learn.microsoft.com/en-us/windows/apps/design/basics/titlebar-design) |
| 密集卡片如何分层 | 用字号、间距和对齐表达层级，减少粗体和装饰 | [Windows 字体](https://learn.microsoft.com/en-us/windows/apps/design/signature-experiences/typography)、[布局间距](https://learn.microsoft.com/en-us/windows/apps/design/basics/content-basics) |
| 设置如何组织 | 独立设置页承载长期配置，游戏页面只保留常用操作 | [PowerToys 设置](https://learn.microsoft.com/windows/powertoys/general) |

## 可复核材料

[原型](../design-preview/system/prototypes.html)用于比较标题栏、设置页与弹窗方案。[测量数据](../design-preview/system/prototype-metrics.json)和[截图](../design-preview/system/shots/)只代表原型。最终效果以 GPUI 窗口复测为准。

新增研究只记录会影响选型的问题、结论和证据。已确认的行为更新到相应规范，实验过程不逐轮追加。
