# ledata_py — Agent 向使用文档

`ledata_py` 是 LEData 的 Python 绑定：LED 器件测试数据提取与消费（xlsx / xls / xlsm / xlsb / ods / txt / tsv，以及配置目录里适配的其他格式）。
**与 LEData GUI 使用同一份 Rust 核心（ledata-core），数据口径完全一致。**

## 安装/构建（开发环境）

```shell
# 仓库根目录
uv venv .venv && source .venv/Scripts/activate
uv pip install maturin pytest numpy
cd crates/ledata-py && maturin develop --release
```

更新绑定后必须重新 `maturin develop`（editable 安装会遮蔽手动拷贝的 pyd）。

内置的格式配置是安装目录 `builtin-configs\` 下的数据文件（随安装包分发，运行时读取，只读）。开发环境里
扩展模块在 site-packages 下、旁边没有这个目录：直接使用 `ledata_py` 前把环境变量 `LEDATA_BUILTIN_DIR`
指到仓库的 `src-tauri\resources\builtin-configs`（pytest 与三方对拍已自动设置），否则只有配置目录里的
用户配置可用。`cargo run -p ledata-cli` 同理（`tauri dev` / 构建过 App 之后，`target\debug\` 下有一份）。

## API 一览

```python
import ledata_py as lp

# —— 解析（全量读取，与 GUI 一致）——
chip, warning = lp.parse_file(r"D:\data\20260703 101945,Data,02.xlsx")
#   warning: str | None，文案与 GUI 弹窗一致（"… 光谱文件缺失 / 光谱文件不匹配"）
result = lp.parse_dir(r"D:\data")
result.chips; result.warnings; result.errors
#   按各份格式配置决定找不找子目录（files.depth；内置格式只看打开的这一层）；
#   片名取自目录名的格式，同一个目录里的数据文件合成一片
lp.parse_file(path, config=r"D:\demo.json")   # config：只用这一份配置文件（适配新格式时实测用）
lp.parse_dir(path, config=...)                 #   文件不存在或不合法 → InvalidConfigError

# —— 配置（内置配置 + 配置目录里的用户配置）——
lp.config_dir()        # 配置目录（str | None）；环境变量 LEDATA_CONFIG_DIR 可覆盖
lp.list_formats()      # {"dir": …, "builtin_dir": …, "backup_dir": …, "formats": [{name, source, extensions, priority}], "problems": [...]}
#   builtin_dir：安装目录下的内置配置目录（只读；找不到时 None，内置格式不可用），环境变量 LEDATA_BUILTIN_DIR 可覆盖
#   backup_dir：配置备份目录（用户文档下的 LEData\configs；Agent 适配或修改配置后把配置文件复制一份到这里）
#   formats 按尝试顺序（内置在前）；source 是 "内置" 或配置文件路径；problems 是有错、已忽略的配置

# —— 数据对象 ——
chip.name                    # "02"
chip.format                  # 读出这片子的配置名，如 "xpqy-rowblocks"
chip.devices                 # list[DeviceData | None]；槽位数由格式配置决定（内置格式 8 槽位，GUI 玻片 A-H）
d = chip.devices[1]          # 空位为 None
d.name                       # "S2@02"
d.is_vis                     # 可见光（True）/ 红外（False）
d.slot                       # 槽位号，从 0 起
d.u; d.j; d.luminance; d.eqe # np.ndarray[float64]，每次访问都拷贝
d.wavelength                 # 内置新格式按配置的波长窗口为 655 点
d.spectra                    # 2D (n_u, n_wavelength)，行 = 电压索引
d.max_j; d.max_lumi; d.max_eqe; d.valid_eqe
d.leak_j                     # float；没有开压前的点时是 nan（CLI 摘要 JSON 里是 null）
d.to_json()                  # 全量 JSON，字段与 GUI JSON 契约一致
d.to_dict(); chip.to_json()

# —— Agent 摘要（默认无原始数组，保护上下文）——
chip.summary()               # dict，与 CLI 输出同构
# { name, devices: [ { slot, name, is_vis, max_j, max_lumi, max_eqe,
#   valid_eqe, leak_j, n_points, u_min, u_max, spectra: None } | None ] }
chip.summary(voltage=3.5)    # 附加 spectra: { requested_voltage, matched_voltage, matched_index }

# —— 按电压消费光谱（解析全量，匹配在消费层）——
pt = d.spectrum_at(3.5)      # Device 级 → SpectrumPoint | None
pts = chip.spectra_at(3.5)           # Chip 级：所有有数据器件各自匹配
pts = chip.spectra_at(3.5, site="2") # site 过滤（"2" / "S2@02" 均可，宽松匹配）
pt.requested_voltage; pt.matched_voltage; pt.matched_index
pt.wavelength; pt.values             # np.ndarray

# —— 导出（与 GUI"复制性能/光谱数据"逐字符同口径，Origin/Excel 直贴）——
lp.performance_csv([d for d in chip.devices if d]) -> str
lp.spectra_csv(devices, u_index) -> str

# —— 异常族（中文文案沿用 GUI）——
lp.LeDataError
├─ lp.UnsupportedFormatError   # "<file> 表格的格式不受支持"
├─ lp.EmptyDirError            # "该目录为空"
├─ lp.NoSupportedDataError     # "该目录下没有找到符合支持格式的数据表格"
├─ lp.InvalidPathError         # 路径不存在 / 文件目录类型不符（绑定层前置校验）
└─ lp.InvalidConfigError       # config= 指向的配置文件不存在或不合法
```

## 行为说明

- **光谱**：解析始终全量读入（与 GUI 一致）；"不指定就不提取"指输出/导出层
  不含光谱段。`spectrum_at` 无光谱数据（warning 场景）时返回 None。
- **电压匹配**：器件在各自电压列取 `argmin(|u - V|)`，并列取先出现者。
- **warning 是忠实行为**：真实样例中光谱行数与扫描点数不符时会得到
  "光谱文件不匹配"，与 GUI 弹窗一致，性能数据不受影响。
- **异常状态不 panic**：读不出、对不上的文件都作为错误或提示返回（统一登记在
  `ledata-core` 的 `status.rs`：停在哪一步、为什么）。目录里个别文件读不出来
  只进 `errors`，其余文件照常。
- **配置**：配置目录或内置配置目录里有出错的配置不影响解析，问题列在 `list_formats()["problems"]`。
- **目录解析**：找不找子目录由各份格式配置的 `files.depth` 决定（内置格式只看打开的这一层）；
  片名取自目录名的格式，同一个目录里的数据文件合成一片。被某份配置当光谱读过的文件
  （配套的光谱文件，含每个电压一个文件的）是附属文件，不再当成主数据文件去试别的配置。
- **漏电流**：第一个数据点的亮度就大于 0 的器件没有"开压前"的点，`leak_j` 是 `nan`
  （CLI 摘要 JSON 里是 `null`，GUI 玻片图上显示品红色）；排序、比较前先滤掉。

## 相关工具

- CLI：`crates/ledata-cli`，输出与 `chip.summary()` 同构（`formats` 与 `chips` 平行，是各片子用的配置名），退出码 0/1/2：
  `ledata-cli <path> [--voltage V] [--site 1A] [--full] [--csv performance|spectra]`
  `--format <配置名>` / `--config <配置文件>`（只用一份配置）、`--debug`（stderr：每份配置停在哪一步）、
  `--list-formats`（内置配置目录、配置目录、可用配置、有错的配置）、`--config-dir`。
- 格式适配：其他测试设备的格式写一份配置放进配置目录即可读取，见技能 `ledata-format-adapt`；
  同事分享的现成配置文件交给 Agent 安装即可。
- 三方对拍（TS↔Rust↔Python 导出口径）：`.venv/Scripts/python tests/golden/run_golden.py`
