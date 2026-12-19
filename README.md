<h1 align="center">
  <img src="./src-tauri/icons/icon.png" alt="LEData" width="128" />
  <br>
  LEData
  <br>
</h1>
<h3 align="center">基于<a href="https://github.com/tauri-apps/tauri">Tauri</a>开发的LED器件测试数据可视化浏览器
</h3>

LEData 面向 OLED / PeLED 器件的日常科研：打开器件测试系统导出的性能与光谱数据文件，在整片 Mapping 上查看各器件点的性能分布，交互式对比器件的电流密度-电压、亮度-电压、EQE-亮度曲线与电致发光光谱，并把曲线数据导出到 Origin / Excel。

内置支持多种常见的器件性能数据文件格式（电子表格与文本表格）；其他测试设备、测试软件导出的格式，交给 AI Agent 做一次"格式适配"即可读取，无需更新软件，适配好的配置文件还可以在课题组成员之间分享。

## 下载安装
请到发布页下载安装包：[Release page](https://github.com/prcxhy/ledata/releases)<br>

## 预览
![预览](./docs/preview.png)

## 功能
- LED器件测试数据交互式可视化
  - 器件性能概览Mapping (Mapping到器件点颜色上，越红值越大)，支持以下模式：
    - **最大亮度/辐照度**
    - **最大EQE**
    - **最大有效EQE** - 排除亮度小于该器件最大亮度10%的点后, 剩余EQE数据中的最大值
    - **最大电流密度**
    - **平均漏电流** (⚠️可能不准⚠️)
  - 器件性能曲线 (**电流密度-电压、亮度/辐照度-电压、EQE-亮度/辐照度**) 交互式展示
  - 器件不同电压下发光**光谱数据**的交互式展示
- 数据导出
  - 复制器件**性能数据、光谱数据**到剪贴板：采用制表符分隔，**可直接粘贴**到 Origin 或 Excel
  - 图片一键导出 (⚠️仅供预览，勿代替正式科研绘图)
- 格式适配
  - 其他测试设备导出的数据文件：点工具栏**格式适配**复制提示词交给 Agent，由 Agent 分析样例、写一份格式配置并装进配置目录，之后 App 直接读取，无需更新软件
  - 适配好的配置文件可以分享给课题组成员或协作者，对方交给 Agent 安装即可读取同一格式的数据
  - 内置的格式配置随安装包放在安装目录的 `builtin-configs\`（只读）；自己适配的配置放在配置目录 `%APPDATA%\com.ledata.app\configs\`，备份在 `文档\LEData\configs`

## Python / CLI 接口
与 GUI 使用**同一份 Rust 解析核心**（口径完全一致），供自动化脚本与 Agent 调用：
- 安装包内含 `py-interface\`（`ledata_py` 扩展）与 `cli\ledata-cli.exe`，使用方法见安装目录下对应 README；
- 开发者文档：[docs/ledata_py.md](./docs/ledata_py.md)；
- 摘要输出面向 Agent（默认不含原始数组），光谱支持按电压匹配提取（器件/玻片/目录粒度）；
- 安装包内含面向 Agent 的两个技能：数据接口（`ledata-python-interface`）与格式适配（`ledata-format-adapt`），点工具栏的 **"Agent 接入"** / **"格式适配"** 按钮复制安装提示词。

## 桌面App使用提示
- 器件点数据展示筛选
  - 左键单击器件点: 添加/删除单个器件点的数据到对应曲线图展示
  - 左键单击器件玻片: 添加/删除整个玻片上器件点的数据到对应曲线图展示
- 器件性能概览Mapping的异常点排除 (个别过高过红数据导致其余整体Mapping过暗)
  - 右键单击器件点: 在Mapping时排除/包含单个器件点的数据，排除时器件点变为青色
  - 右键单击器件玻片: 在Mapping时排除/包含整个玻片上器件点的数据

## License
GPL-3.0 License. See [License here](./LICENSE) for details.
