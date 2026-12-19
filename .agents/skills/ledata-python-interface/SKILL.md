---
name: ledata-python-interface
description: 用 ledata_py / ledata-cli 提取与导出 LED 器件测试数据（xlsx / xls / xlsm / xlsb / ods / txt / tsv，以及通过格式适配接入的其他格式）。当需要用 Python 或命令行读取器件性能数据、按电压提取光谱、导出 Origin 口径 TSV、或调用 LEData 的数据口径做自动化时使用。也用于理解用户的 LED 器件分析需求（片子/器件点/批次/EQE/光谱等术语）并回答 LEData 桌面应用的使用问题。数据格式不在支持范围内时，转到格式适配技能（ledata-format-adapt）。

---

# LEData 数据接口（LED 器件测试数据分析）

## 这是什么，用户是谁

- **LEData**：LED 器件测试数据工具，包含桌面可视化 App（Tauri GUI）与 Python/CLI 数据接口，二者使用**同一份 Rust 核心**，数据口径完全一致。
- **数据来源**：内置支持犀谱光电 XPQY-EQE 测试设备客户端导出的两类格式（xlsx 数据表格，新格式配套 `VASpectrum` 光谱 CSV）、同一电子表格族（xls / xlsm / xlsb / ods）与文本参考格式（txt / tsv）。其他测试设备的格式通过**格式适配**接入。
- **格式适配**：LEData 读数据靠格式配置（一份 JSON 描述一种表格怎么读）。内置的几种随安装包放在安装目录的 `builtin-configs\`（只读）；自己适配的放进配置目录即生效，配置文件可以分享给同学直接装上。内置范围之外的设备数据、或格式变了，由 Agent 分析样例、写配置、用 CLI 实测并安装——这是另一个技能 `ledata-format-adapt`，与安装包一起提供。
- **用户**：LED/OLED 研究人员，做器件表征数据分析，常用 Origin/Excel 与科研绘图工具。
- **一句话**：用户加载一批测试文件后，可以看器件点分布性能图（Mapping）、画电流密度-电压/亮度-电压/EQE-亮度曲线、按电压查看发光光谱、把曲线数据导出成 Origin 可直接粘贴的表格。

## 术语映射（用户的话 → 本项目概念）

| 用户可能说 | 本项目概念 | 接口对象 |
| --- | --- | --- |
| 片子 / 芯片 / 文件 / 样品片 | Chip（一次测试的玻片；槽位数由格式配置决定，内置格式是 8 个 A–H） | `parse_file` 返回的 `Chip`；目录解析结果里的 `chips[i]` |
| 点 / 器件 / Site / 像素 / 单元 | Device（片上的器件点） | `chip.devices[slot]`；名字形如 `S1A@chip`（S+槽位号+位点字母） |
| 这一批 / 一批片子 / 目录 | 数据目录（同批制备+测试的多个片子：每片一个文件，或每片一个目录——由格式配置决定） | `parse_dir` → `DirResult.chips` |
| 亮度 / L / cd/m² | Luminance（红外器件为 Radiance 辐照度） | `d.luminance`、`d.max_lumi` |
| 电流密度 / J | J (mA/cm²) | `d.j`、`d.max_j` |
| 电压 / U / V | 驱动电压扫描点 | `d.u`；`spectrum_at(3.5)` 的参数就是电压 |
| EQE / 外量子效率 / 效率 | EQE (%) | `d.eqe`、`d.max_eqe` |
| 有效 EQE | 亮度 ≥ 10% 最大亮度区间内的最大 EQE | `d.valid_eqe` |
| 漏电流 / 漏电 | 开压前 J 均值（**口径可能不准**，向用户转述时要提醒）；第一个点亮度就大于 0 的器件没有开压前的点，是空值 | `d.leak_j`（Python 里是 `nan`，CLI 摘要 JSON 里是 `null`；排序、比较前先滤掉） |
| 光谱 / EL 光谱 / 发光光谱 | 某电压下的波长-强度分布（内置格式 655 个波长点） | `d.spectra`、`spectrum_at(v)`、`spectra_csv` |
| 表格 / 数据文件 / 测试文件 | 设备导出的数据文件（内置格式是 xlsx，新格式配套光谱 CSV） | `parse_file(path)` |

GUI 玻片图按槽位排列器件，对应 `devices` 的下标，空槽位为 `null`；内置格式是 8 个位置 A–H（0–7）。

## 桌面 App（GUI）有什么

用户问"软件怎么用"时可参考：

- **打开数据**：工具栏"打开文件"（单个数据文件）或"打开文件夹"（整个目录批量加载；有的格式会连子目录一起找，由格式配置决定）。
- **器件性能 Mapping**：左侧玻片图按所选模式给器件点着色（越红值越大），模式有：最大亮度/辐照度、最大 EQE、有效 EQE、最大电流密度、平均漏电流（不准，仅供参考；漏电流为空的器件不参与配色，显示品红色）；右键器件点/玻片可排除异常点。
- **绘制曲线**：左键点选器件点（或玻片全选）加入右侧绘图；三张图——J/亮度-电压（双 Y 轴）、EQE-亮度（可切对数轴）、光谱（滑块选电压）。每个器件点的曲线颜色固定绑定该器件，增删其他器件不会改变颜色。
- **导出**："复制性能数据/复制光谱数据"到剪贴板（制表符分隔，Origin/Excel 直接粘贴）；"导出图片"（PNG，仅供预览）。
- **Agent 接入**：工具栏右侧按钮，一键复制接入提示词——按提示把两个技能（数据接口、格式适配）安装到你的 Agent（数据接口就是你正在读的这份文件）。
- **格式适配**："Agent 接入"旁边的按钮，一键复制提示词——让 Agent 安装格式适配技能（`ledata-format-adapt`）。LEData 打不开某台设备的数据、或数据格式变了时用它。

## Python/CLI 接口能力（大白话 + 例句）

接口定位：批量、可编程地拿到与 GUI 完全相同口径的数据。**默认输出摘要（无原始数组）**，避免撑爆 Agent 上下文；需要原始曲线时再显式取。

| 用户原话（例） | 应该做什么 |
| --- | --- |
| "这批片子里哪个点 EQE 最高？" | `parse_dir` + 对 `chip.summary()` 的 `max_eqe` 排序 |
| "看看 S2 漏电怎么样 / 哪个点漏电大" | summary 的 `leak_j` 排序（先滤掉 `nan`；提醒口径可能不准） |
| "提取 3.5V 下片子 c1 的 S2 光谱" | `parse_file` + `chip.spectra_at(3.5, site="S2@c1")` |
| "把曲线数据导出成 Origin 能贴的表" | `performance_csv(devices)` / `spectra_csv(devices, u_index)` |
| "3.5V 和 4V 的光谱有啥区别" | 两次 `spectrum_at`，对比 `values` |
| "画个 J-V 曲线" | 取 `d.u`/`d.j` 数组后由你（Agent）用 matplotlib 自绘 |
| "哪个点失效了/数据不完整" | summary 里 `n_points` 异常、槽位为 `null` 的器件 |

CLI 版本把上面每件事做成命令行参数（`ledata-cli <路径> [--voltage V] [--site 1A] [--full] [--csv performance|spectra]`），适合没有 Python 环境时子进程调用。

## 环境

需自备 Python ≥ 3.10 与 numpy。

```python
import sys
sys.path.insert(0, r"<LEDATA_INSTALL_DIR>\py-interface")
import ledata_py as lp
```

- `<LEDATA_INSTALL_DIR>` 为 LEData 的实际安装目录（桌面 App 的 exe 所在目录，如 `C:\Program Files\ledata`）。
- 必须 `sys.path.insert(0, ...)`，验证 `lp.__file__` 指向安装目录下的 py-interface。
- CLI：`<LEDATA_INSTALL_DIR>\cli\ledata-cli.exe`

## 典型任务

### 提取性能数据（Agent 场景，先读摘要）

```python
import ledata_py as lp
chip, warning = lp.parse_file(path)     # warning 文案与 GUI 弹窗一致，非 None 时如实转述
summary = chip.summary()                # 五指标 + n_points/u_min/u_max，无原始数组
chip.format                             # 读出这片子的配置名（如 "xpqy-rowblocks"）
```

- `parse_file(path, config=配置文件路径)` / `parse_dir(path, config=…)`：只用这一份配置文件解析（适配新格式时实测用）；`lp.config_dir()` 查配置目录，`lp.list_formats()` 查配置目录、内置配置目录与可用的配置。
- `parse_dir` 找不找子目录由各份格式配置决定（内置格式只看打开的这一层）；片名取自目录名的格式，同一个目录里的数据文件合成一片。
- 不要直接 `chip.to_json()` 或访问 `d.spectra`（全量矩阵很大，吃上下文）；摘要不够用时再按需取数。

### 按电压提取光谱

```python
pt = chip.devices[1].spectrum_at(3.5)       # 单器件
pts = chip.spectra_at(3.5)                  # 整片（各器件各自匹配）
pts = chip.spectra_at(3.5, site="2")        # site 过滤，"2"/"S2@02" 均可
```

- 匹配规则：各自电压列 `argmin(|u − V|)`，并列取先出现者；
- 无光谱数据（warning 场景）时返回 None；
- 光谱数据在解析时全量读入，"不提取"只发生在输出/消费层。

### 导出 Origin 口径 TSV

```python
devices = [d for d in chip.devices if d]
tsv = lp.performance_csv(devices)             # 与 GUI"复制性能数据"逐字符一致
tsv = lp.spectra_csv(devices, u_index)        # 与 GUI"复制光谱数据"一致
```

### 命令行（子进程场景）

```
ledata-cli <path>                        # 摘要 JSON（与 chip.summary() 同构）
ledata-cli <path> --voltage 3.5 --site 1A
ledata-cli <path> --full                 # 全量（大！确认需要再用）
ledata-cli <path> --csv performance      # GUI 同口径 TSV 到 stdout
ledata-cli <path> --format <配置名>       # 只用这一份已安装的配置
ledata-cli <path> --config <配置文件>     # 只用这一份配置文件（适配新格式时实测）
ledata-cli <path> --debug                # stderr：读不出来时每份配置停在哪一步
ledata-cli --list-formats                # 内置配置目录、配置目录、可用配置、有错的配置
ledata-cli --config-dir                  # 配置目录
```

退出码：0 成功 / 1 数据类失败（`--list-formats` 发现有错的配置、或找不到内置配置目录时也是 1）/ 2 用法错误。输出里与 `chips` 平行的 `formats` 是每个片子实际用的配置名；配置目录里有出错的配置时在 stderr 提示一次。

## 注意

- 异常族：`LeDataError` ← `UnsupportedFormatError` / `EmptyDirError` /
  `NoSupportedDataError` / `InvalidPathError` / `InvalidConfigError`（`config=` 指向的
  配置文件不存在或不合法）（中文文案，与 GUI 一致）。
- 目录里混入读不出来的数据文件（损坏、不是数据）会作为 per-file 错误返回（GUI 弹窗、
  `DirResult.errors`、CLI `errors` 字段），其余文件正常解析，不是整体失败。
- 文件名不在任何配置候选范围里的文件（如光谱 CSV）会被自动忽略，无需预处理；
  被某份配置当光谱读过的文件（配套的光谱文件）也不再当成主数据文件去试。
- `leak_j` 可能是 `nan`（没有开压前的点）：按漏电流排序或筛选时先滤掉，别拿它去比较。

### 打不开数据时怎么办

遇到 `UnsupportedFormatError`、`DirResult.errors`、CLI 退出码 1 的"…表格的格式不受支持"（加 `--debug` 能看到每份配置停在哪一步）：

1. **先排除偶发情况**：
   - 文件是 0 字节、明显损坏（请用户重新导出）；
   - 其实不是数据文件：说明文档、临时文件，或被当成主文件的光谱附属文件（移走再试）；
   - 同一批里别的文件正常——那就是个别文件的问题，不是格式不支持。
2. **查配置**：`lp.list_formats()["problems"]`（CLI `--list-formats`）——配置目录、内置配置目录里有没有加载失败的配置。
3. **询问用户**：都排除了，就问——这是新的数据格式、或第一次用 LEData 读这台设备的数据吗？
   需要的话把示例数据文件发来，我用格式适配技能来适配。**用户同意后再开始，不自作主张写配置。**
4. **没装格式适配技能**：请用户点 App 里的"格式适配"按钮，按复制出的提示词安装。
