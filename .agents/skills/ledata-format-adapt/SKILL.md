---
name: ledata-format-adapt
description: 为 LEData（LED 器件测试数据工具）适配新的测试数据文件格式。分析测试设备导出的样例文件，写一份格式配置（JSON），用 ledata-cli 实测并安装到配置目录，之后 LEData 桌面 App、ledata-cli、ledata_py 都能直接读。当用户说 LEData 打不开数据、报"表格的格式不受支持"、换了测试设备或数据格式变了、第一次用 LEData 读某台设备的数据、拿到了别人分享的配置文件要装上，或者要新增、修改、排查格式配置时使用。
---

# LEData 格式适配

适用版本：LEData 2.0.0。CLI 在 `<LEDATA_INSTALL_DIR>\cli\ledata-cli.exe`，配置目录是 `<LEDATA_CONFIG_DIR>`，配置备份目录是 `<LEDATA_CONFIG_BACKUP_DIR>`。

## 这是什么

LEData 读测试数据不靠写死的代码，靠**格式配置**：一份 JSON 描述一种表格怎么读——哪个 sheet、表头在哪、器件怎么排、哪几列是电压 / 电流密度 / 亮度 / EQE、光谱在哪。桌面 App、`ledata-cli`、`ledata_py`（Python）共用同一套配置。

- 内置 3 份：`xpqy-columnbands`、`xpqy-rowblocks`（犀谱光电 XPQY-EQE 设备的两类导出格式）、`text-tsv`（文本参考格式）。它们是安装目录 `builtin-configs\` 里的数据文件，随安装包更新，**只读**：不要在里面新建、修改、删除文件。要照着内置配置改，复制一份到别处再改，并换掉 `name`。
- 其他格式：**写一份配置，放进配置目录，立即生效**——不改程序、不重启 App，App / CLI / Python 都能读。读数据时先试内置配置、再试用户配置（`priority` 相同时）。
- 这件事叫"格式适配"。成果是配置目录里的一个 `.json` 文件——它就是这种格式的全部，可以发给同事直接装上用（见"装一份现成的配置文件"）。

## 什么时候用

- LEData 打开数据时报"表格的格式不受支持"；
- 换了测试设备，或设备的导出格式变了；
- 第一次用 LEData 读某台设备的数据；
- 拿到了一份现成的配置文件（同事分享的、或以前适配好的）：装上用，或它读不了新导出的数据、要修改；
- 要修改、停用、排查已有的格式配置。

不适用：数据本身有问题（文件损坏、导出不完整）——先请用户重新导出。

## 路径

| 用途 | 路径 |
| --- | --- |
| CLI | `<LEDATA_INSTALL_DIR>\cli\ledata-cli.exe` |
| 内置配置目录 | `<LEDATA_INSTALL_DIR>\builtin-configs`（只读，随安装包更新） |
| 配置目录 | `<LEDATA_CONFIG_DIR>` |
| 配置备份目录 | `<LEDATA_CONFIG_BACKUP_DIR>`（用户的文档目录下；每次适配或修改配置后把配置文件复制一份到这里） |

`<…>` 是占位符，安装本技能时已替换成实际路径。读到的还是尖括号原样，说明技能没装好：请用户在 LEData App 里点"格式适配"按钮，按复制出的提示词重新安装。

## 动手之前

1. **核对 CLI**：运行 `ledata-cli.exe --version` 和 `--help`。
   - 能不能用只看 `--help`：有 `--list-formats`、`--config`、`--debug` 就可以继续，版本号比 2.0.0 低也不用管（版本号要等发布时才升，不用提醒用户升级）。版本号比 2.0.0 高时本技能可能有滞后，建议用户重新点一次 App 里的"格式适配"按钮更新技能。
   - 没有这几个参数：LEData 是 2.0 之前的版本，格式适配用不了。请用户升级 LEData 后再来。
2. **看现状**：`ledata-cli.exe --list-formats`——开头几行是内置配置目录、配置目录、配置备份目录，之后是已有哪些配置、哪些加载失败。有失败的先把原因告诉用户（见"配置本身的错误"）。输出"内置配置目录：没有找到"、或内置配置目录里有有错的配置，说明安装不完整：内置的格式都读不了，请用户重新安装 LEData。
3. **确认配置目录**：`ledata-cli.exe --config-dir`。
4. **要样例**：1–2 个主数据文件，有配套光谱文件的一并要，**保持原文件名、放在同一个目录**（光谱文件靠文件名在同一目录里找）。先告诉用户：你会在本地读取样例文件的内容，读到的数据会进入你的上下文。

## 装一份现成的配置文件

用户给你一个配置文件（`.json`）时不用从头适配：课题组里有人适配好一种格式后把配置文件分享出来，装上就能读同一格式的数据。

1. **核对 CLI**：同"动手之前"第 1 步。
2. **看现状**：`ledata-cli.exe --list-formats`。配置名已经存在（内置的、或配置目录里已有的）时装不上，清单的"有错的配置"里会写"重名"：问用户是替换旧的（删掉旧文件）还是给新的改名（改 `name`），不要自己决定。
3. **校验**：`ledata-cli.exe --config "<配置文件.json>"`。不合法（退出码 2）就把原文告诉用户，问清这份配置的来路——不要替用户改一份冒充"现成的"。
4. **实测**：向用户要 1–2 个这种格式的样例数据文件（要求同"动手之前"第 4 步），`ledata-cli.exe "<样例文件>" --config "<配置文件.json>"`，按 ⑤ 核对。读不出来、数值不对：配置和数据对不上，转"适配流程"③–⑤ 修改。
5. **安装**：按 ⑥ 做，第 1 步改为把用户给的文件复制到 `<LEDATA_CONFIG_DIR>\<配置名>.json`；⑥ 的第 5 步（确认没有抢别的格式的文件）照做。
6. **收尾**：按 ⑦，包括把配置文件备份到 `<LEDATA_CONFIG_BACKUP_DIR>`。

手头没有样例、校验又通过时也可以先装上，但要告诉用户这份配置没有实测过，请在 App 里打开数据验证；读不出来再把样例发来。

## 适配流程

一共七步。配置读不通是常态，④→③ 来回几轮很正常，`--debug` 会告诉你停在哪一步。

### ① 看清样例

用你手头的工具看（电子表格：Python 的 openpyxl / pandas 或电子表格技能；文本文件直接读前几十行，注意 GBK、UTF-16 编码很常见）。弄清：

- **文件**：扩展名、编码；主数据文件与光谱文件的文件名规律（芯片名在文件名的哪一段）；数据在哪个 sheet（文本文件：分不分节）。
- **结构**：表头在哪几行、上面有没有说明行；器件怎么排——上下堆叠（行块）、左右并排（列块）、整张表一个器件、还是每个 sheet / 每节一个器件；块与块之间怎么隔开；每个器件多少行。
- **内容**：哪一列是电压、电流密度、亮度、EQE；器件名写在哪一格；器件怎么编号；表尾有没有统计行、每块上方有没有重复的表头。
- **光谱**：有没有；和性能同文件（另外的 sheet，或同一张 sheet 的一个区域）还是独立文件；一张表装全部器件还是一器件一张；行是电压点还是波长点。

### ② 问清字段含义

下面这些**从样例看不出来就必须问用户，不猜**：

- 哪几列是电压 / 电流密度 / 亮度 / EQE，各自的**单位**；
- 器件怎么排、怎么命名、怎么编号（编号从 0 还是从 1 起）；片子的名字从哪来；
- 数据文件在目录里怎么放：一个器件一个子目录？有没有玻片一级的目录？子目录名有没有共用标识？用户平时打开哪一层；
- 有没有光谱、在哪个文件、哪个 sheet。

单位要特别当心。LEData 的口径是电压 V、电流密度 mA/cm²、亮度 cd/m²、EQE %；样例的单位与此不同时用 `unit_scale` 换算（见"配置规范"的 `performance`）。**EQE 要问清是百分数还是小数**（`5.9` 还是 `0.059`），电流密度要问清是 mA/cm² 还是 A/cm²——这两种最常见。系数写错不报错、数值整体差一个倍数，所以要问，不要看数值的大小去猜。

这些问题问清楚之前不要开始写配置（③）；用户明确说"你看着办"的才可以自己定。

### ③ 写配置

按下面的顺序定，每一步只依赖前面各步的结论（字段含义见"配置规范"）：

1. **读取器与编码**：电子表格（xlsx / xls / xlsm / xlsb / ods）用 `spreadsheet`；文本文件用 `text`，定分列符、编码。
2. **文件范围**：`files.include` 只匹配这种格式的文件——写固定的文件名（如 `PEQE.txt`），或带这种格式独有片段的通配（如 `*Data,*.xlsx`、`*-PEQE.txt`）。**不要写 `*.txt`、`*.csv` 这类宽通配**：内置的文本参考格式也认 `*.txt`，别的软件也常导出 txt / csv。宽通配的配置会去试每一个文本文件：读不出来的刷一屏报错；"读得出来"的更糟——别的格式的数据被按错误的列读出来，一个错都不报。用户的文件要改名才分得开时，和用户约定一个固定的片段（如 `器件2-PEQE.txt`），include 写 `*-PEQE.txt`。数据文件在子目录里时，`files.depth` 写要往下找的层数（默认只看打开的这一层）。通配写不出文件名的规律时（如"不以 `-power`、`-sd` 结尾的才是性能文件"），加 `files.name` 名字规则（正则）：对不上规则的文件在读之前就筛掉，`include` 也可以相应放宽。
3. **芯片名**：`chip_name`。文件名分不清片子（例如都叫 `PEQE.txt`）而目录名能分清时，取自目录名；片名在文件名或目录名的中间时，用名字规则取（`file_rule` / `dir_rule`）——见"配置规范"里"片子的单位"和几种常见的数据组织。
4. **记录方向与块布局**：`record_axis` → `layout` → `header` → `data` 规则。
5. **四个字段**：`fields`；单位与 LEData 口径不同的，写 `unit_scale`（EQE 是小数、电流密度是 A/cm² 这类情况）。
6. **器件名与编号**：`device_name`、`site_number`（来源可以是表格里的内容、目录名、文件名主干，或名字规则里的 `site` 组）。
7. **槽位**：`device_slots`。
8. **光谱**：`spectra`。同文件的直接配；独立文件时一个片子一个文件的用 `external_file`（光谱文件写进 `files.exclude`），每个电压点一个文件的用 `external_per_point`（通配里用 `<u>`、或正则里用 `(?<u>…)` 标出电压）。
9. **附加规则**：`match`（见下一行）、`variants`、`empty_filter`、`transforms`。
   - `match`：按列号取字段的配置**必须写** `grid_width` 或 `header_text` 其一（不写校验不过）。引擎不检查"读出来的数据像不像话"，按列号取字段时几乎什么表都能"读出来"。`grid_width`（列数）最省事；列数可能变的格式用 `header_text`（表头里最稳定的词）把别的文件挡在「格式识别」这一步。
   - `priority` 不要轻易加：它让这份配置排到内置配置前面，加了就必须做 ⑥ 的第 5 步。

### ④ 实测

```bat
ledata-cli.exe "<样例文件>" --config "<配置文件.json>"
```

- 只校验配置、不读数据：`ledata-cli.exe --config "<配置文件.json>"`。
- 读不出来：加 `--debug`，stderr 里每个配置一行，写明停在哪一步、为什么：

```
[debug] c1：demo：停在「器件命名」：器件名 "Unit1" 不以 "Site" 开头
c1 表格的格式不受支持
```

  按「」里的步骤和后面的原因，到"报错对照"里找改法，改完再测。
- `配置文件 … 不合法：字段路径：原因`（退出码 2）是配置本身没通过校验，还没开始读数据：按字段路径改，组合上的要求见"组合约束清单"。

### ⑤ 核对

读通之后对照默认输出的摘要 JSON（`chips[i].devices[]` 每个器件有 `name`、`slot`、`n_points`、`u_min`、`u_max`、`max_j`、`max_lumi`、`max_eqe`、`valid_eqe`、`leak_j`；`formats[i]` 是读这片子用的配置名）：

- 器件个数、槽位、名字对不对；每个器件的点数对不对（电压明显下跌——低于上一点的整数部分，例如 3.2 V 之后出现 2.9 V——时，从那一点起会被当成击穿截掉，`n_points` 会变少）；
- 五个指标的量级对不对（尤其单位）；
- `leak_j` 是 `null` 不算错：第一个数据点的亮度就大于 0 的器件没有"开压前"的点，漏电流是空值；
- **请用户对照设备软件或 Excel 核对 1–2 个数值**，确认无误再往下走。

### ⑥ 安装

1. 把配置文件复制到 `<LEDATA_CONFIG_DIR>\<配置名>.json`。目录还不存在就先建出来（第一次使用时通常还没有这个目录）；拿不准路径就 `ledata-cli.exe --config-dir`。
2. `ledata-cli.exe --list-formats`：清单里有它，且没有"有错的配置"。
3. 不带 `--config` 复测：`ledata-cli.exe "<样例文件>" --debug`。看 `由 … 读出` 那一行：
   - 是你的配置：继续第 4 步；
   - 是别的配置（多半是内置的）：它排在你前面。先收窄你的 `files.include`，别和它抢同一批文件名；确实要排到前面时才给配置加 `"priority": 1`，加完必须做第 5 步。
4. 整个目录测一遍：`ledata-cli.exe "<样例目录>"`，看 `warnings` 和 `errors`。目录里不属于这种格式的文件（如设备的日志）会被别的配置逐个尝试并报错，这不影响你的配置，但要在 ⑦ 告诉用户。配置里配了的光谱文件（`external_file`、`external_per_point`）不会：读过主数据文件之后它们就是附属文件。
5. **确认没有抢别的格式的文件**（装好之后才能做，必须做）。挑几个不是这种格式的文件各读一次，加 `--debug`：同目录里的其他文件、以前能读的文件；你的配置认 `.txt` 的话，至少拿一个内置文本格式的 `.txt`。它们应该仍由原来的配置读出，或者报"格式不受支持"。**`由 <你的配置> 读出` 出现在这样的文件上就是抢了**：数据会被按错误的列读出来，一个错都不报。回头收窄 `files.include`、给 `match` 加条件、必要时去掉 `priority`，改到不抢为止。

### ⑦ 收尾

**先备份**：把最终的配置文件复制一份到 `<LEDATA_CONFIG_BACKUP_DIR>\<配置名>.json`（目录还不存在就建出来；已有同名的就覆盖）。这是用户文档目录下一个好找的位置，**每次**做完适配、或修改了已有的配置（配置目录里的、用户发来的）都要把最新的复制过去。

再告诉用户：

- 配置文件在哪、叫什么；想停用就删掉这个文件；
- 副本在 `<LEDATA_CONFIG_BACKUP_DIR>\<配置名>.json`：把这个文件发给课题组的同学或其他用 LEData 的协作者，对方让 Agent 装上（或自己放进配置目录）就能读同一格式的数据；
- 请用户在 LEData App 里"打开文件 / 打开文件夹"验证一遍 Mapping 和曲线；
- 数据目录里还有别的文本文件（例如设备的日志、没有适配的光谱文件）时，"打开文件夹"会把它们都试一遍并逐个提示"格式不受支持"：改用"打开文件"只开主数据文件，或把主数据文件单独放一个目录。配置里配了的光谱文件（含每个电压一个文件的）不算在内，打开文件夹不会再去试它们；
- 以后格式再变，把新的样例发给你，改这份配置就行。

## 配置规范

以引擎的配置结构为准。所有 key 都区分大小写、用 snake_case；**行号、列号、序号一律从 0 起**（报错文案里说的是从 1 起的数）。不认识的字段会被拒绝，报错里给出字段路径。

### 顶层

```jsonc
{
  "name": "my-format",                 // 必填。配置名，不能与已有配置重名
  "priority": 0,                       // 可选，默认 0。多份配置都适用时大的在前
  "files": { "include": ["my-device-*.csv"] }, // 必填。哪些文件归这份配置：只写这种格式的文件名，别用 *.csv 这样的宽通配
  "reader": { "kind": "spreadsheet" }, // 必填。怎么把文件读成表格
  "match": {},                         // 可选。廉价的预筛条件
  "chip_name": {},                     // 可选，默认取文件名主干
  "device_kind": "visible",            // 可选，默认 visible
  "performance": {},                   // 必填。性能数据怎么读
  "spectra": {},                       // 可选，默认没有光谱
  "device_slots": {},                  // 可选，默认槽位数 = 器件数
  "empty_filter": "absent_by_layout",  // 可选，默认 absent_by_layout
  "variants": []                       // 可选，默认没有
}
```

### `files`——哪些文件归这份配置

| 字段 | 说明 |
| --- | --- |
| `include` | 文件名通配数组（不分大小写；`*` 任意长度、`?` 单个字符），如 `["PEQE.txt"]`、`["*Data,*.xlsx"]`、`["my-device-*.csv"]`。只匹配这种格式的文件，不要写 `*.txt`、`*.csv`（见"适配流程"③） |
| `exclude` | 可选。从 include 里再排除的通配。独立的光谱文件要写在这里，否则会被当成主数据文件去解析。注意它只管这份配置：别的配置（包括内置的）照样会去试那些文件 |
| `depth` | 可选，默认 0。打开文件夹时连子目录一起找，写几层就找几层（1 = 连下一层的子目录）。默认只看打开的这一层，和内置配置一样；用户的目录是"一层目录下放各器件的数据文件"这类结构时才写 |
| `name` | 可选。主数据文件**文件名主干的名字规则**（正则，对整段主干匹配）。对不上的文件不归这份配置，在读文件之前就筛掉；命名的捕获组给片名、编号、器件名用。见下面的"名字规则" |
| `dir_name` | 可选。数据文件**所在目录名**的名字规则，写法同上；规则也可以用在上一级目录名上，见 `chip_name` 的 `dir_rule` 与 `site_number` 的 `dir_rule` |

`include` 里以字面 `.扩展名` 结尾的写法（`*.txt`、`PEQE.txt`、`export-*.dat`、`*Data,*.xlsx`）决定这种格式能打开的扩展名；App"打开文件"对话框的文件类型由所有可用配置的扩展名汇总而来。`*`、`data*`、`*.t?t` 这类结尾不是字面扩展名的写法不产生扩展名，对话框里选不到那种文件。

**名字规则**（`files.name`、`files.dir_name`，以及光谱定位的 `stem_regex`）是一条正则表达式，对文件名主干或目录名**整段**匹配：不用写 `^` `$`（写了也不碍事），前后多一个字符都不算。命名的捕获组 `(?<名字>…)` 给出各段的内容，其中三个组名有专门的含义：

| 组名 | 含义 | 谁用 |
| --- | --- | --- |
| `chip` | 片子名 | `chip_name` 的 `file_rule` / `dir_rule` |
| `site` | 器件编号（十进制正整数，可以多位） | `site_number` 的 `file_rule` / `dir_rule` |
| `u` | 电压（每个电压一个光谱文件时） | `spectra.locate.stem_regex` |

其他命名组可以在器件名模板里直接当占位符用（如 `{date}`）。几条口径：

- **区分大小写**（通配不分大小写）。要不分大小写，规则开头写 `(?i)`。
- 编号写 `[0-9]`，不要写 `\d`（`\d` 连全角数字也认）。JSON 里反斜杠要写两个：`"[0-9]"` 不用转义，`"\\d"` 要。
- 一个组名在规则里只能出现一次。要它可有可无，把整组写成可选的：`(?:-R(?<site>[0-9]+))?`——这次没取到时，用它的 `chip_name` / `site_number` 会停在「格式识别」。
- 规则编译不过，配置加载时就拦下：`files.name：正则表达式无法解析：…`。

例如 `"name": "(?<chip>[A-Za-z]+[0-9]+)-R(?<site>[0-9]+)-[0-9]{6}-[0-9]{6}"` 认下 `A3-R3-261217-171034`（片名 `A3`、编号 `3`），不认 `A3-R3-261217-171034-power`（整段对不上）。单独打开一个对不上规则的文件、加 `--debug` 时，原因是"文件名主干 … 不符合 files.name 的规则"。

### `reader`——怎么把文件读成表格

读出来的表格叫**网格**：电子表格一个 sheet 是一个网格，网格名是 sheet 名；文本文件的一节是一个网格。坐标从已用区域的左上角起算（sheet 的数据从 B3 开始，列 0 就是 B 列、行 0 就是第 3 行）。

**电子表格**（按扩展名分派 xlsx / xls / xlsm / xlsb / ods）：`{ "kind": "spreadsheet" }`。读不出的 sheet 跳过。单元格：数字是数值；数字形式的文本也当数值读；布尔是 1 / 0；**日期时间既不是数值也不是文本**（数值字段里按 0 读，不能作器件名）；合并单元格只有左上角那一格有值。

**文本文件**：

```jsonc
{
  "kind": "text",
  "delimiter": ",",              // 必填。见下
  "encoding": "auto",            // 可选，默认 utf8：utf8 / gbk / utf16 / auto
  "skip_lines": 0,               // 可选。跳过文件开头的行数（设备信息、日期）
  "comment_prefix": "#",         // 可选。以这段文字开头的行整行忽略
  "sections": { "split": "blank_line" }, // 可选，默认不分节
  "numbers": { "trim": true },   // 可选。数字怎么认
  "quotes": true                 // 可选，默认 true。字段可以带引号
}
```

- `delimiter`：单个字符（`,`、`\t`、`;`、`|`）按 CSV 规则切，字段可以带引号、引号里可以有换行；`"whitespace"` 按空白切、连续空白算一个；多个字符按这个字符串切。
- `encoding`：`auto` 先看 BOM，再猜 UTF-16，然后严格按 UTF-8、不行再按 GBK。解不出来（非法字节序列）文件就算读不出，不会用替换符凑合。
- `sections`：`{ "split": "blank_line" }` 空行分节（连续空行算一个）；`{ "split": "heading", "prefix": "[Device" }` 以 `prefix` 开头的行是节标题、整行（去首尾空白）是网格名，第一个标题之前的内容忽略。不分节时整个文件是一个网格，**空行保留成空行**（行块布局靠它分隔器件）。
- `numbers`：`trim`（取数值前去掉首尾空白）、`decimal_comma`（`1,5` 即 1.5）、`thousands_separator`（出现即去掉）、`d_exponent`（`1.5D+03` 即 1.5e3）、`null_markers`（表示"没有值"的记号，按空单元格处理）。认不出数字的字段保持原文。

### `match`——预筛

| 字段 | 说明 |
| --- | --- |
| `min_rows` | 网格至少这么多行 |
| `grid_width` | 网格宽度（列数），写一个数或一个数组，如 `[320, 88]` |
| `header_text` | 最后一个表头行里都要出现的文字，写一个字符串或一个数组，如 `"VOLT"`、`["VOLT", "EQE"]`。不分大小写、忽略首尾空白；`along_columns` 时看的是转置后的表头行 |

只对第一个性能网格做这几项廉价检查（行数、列宽按转置前的方向数，表头文字按转置后的方向找），用来让一份配置不去碰别的格式的文件。不满足时停在「格式识别」，原因里写明差在哪。**按列号取字段（`by_index`）的配置必须写 `grid_width` 或 `header_text` 其一**，不写校验不过：引擎不检查"读出来的数据像不像话"，取不到数值的单元格一律按 0 读——按列号取字段的配置几乎任何表都能"读出来"。`grid_width`（列数）是最省事的一道闸；设备软件多导一列就失效的格式用 `header_text`，挑表头里最稳定的词（如 `["VOLT", "EQE"]`），不要挑带单位、可能变的那几个。按表头文字取字段（`by_header_text`）的配置不强制，但也建议写。

`variants` 的 `when` 写法同 `match`，三种条件都能用。

### `chip_name`——片子（芯片）的名字

- `{ "source": "file_stem" }`（默认）：文件名主干（不含目录和扩展名）。
- `{ "source": "filename_parts", "separator": ",", "index": 2 }`：文件名主干按 `separator` 切，取第 `index` 段。
- `{ "source": "dir_name", "up": 1 }`：数据文件上 `up` 级目录的名字（`up` 默认 0，即所在目录）。
- `{ "source": "dir_name_parts", "separator": "-", "index": 0, "up": 0 }`：上 `up` 级目录的名字按 `separator` 切，取第 `index` 段。
- `{ "source": "file_rule" }`：`files.name` 规则里捕获的 `chip` 组。
- `{ "source": "dir_rule", "up": 1 }`：数据文件上 `up` 级目录的名字按 `files.dir_name` 规则捕获的 `chip` 组（`up` 默认 0，即所在目录）。

**片子的单位**：片名取自文件名主干或它的切段（前两种）时，一个数据文件是一片。片名取自文件名规则（`file_rule`）时，**同一个目录里片名相同的文件合成一片**。片名取自目录名、目录名切段或目录名规则（后三种）时，**那个目录就是片子**——打开文件夹时，落在同一个目录下的数据文件合成一片（各文件的器件合到一起再入座）；目录名切段、或按目录名规则取片名时，是同一个上级目录下取出同一个片名的合成一片。按路径认目录，不按名字认：两个批次下各有一个同名的器件目录，是两片。

几种常见的数据组织：

| 用户的目录 | 配置要点 | 结果 |
| --- | --- | --- |
| 器件点目录直接放在一起：`数据\2\PEQE.txt`、`数据\2-2\PEQE.txt` | `depth: 1`；`chip_name: dir_name`；器件名用 `{tag}@{chip}` | 每个器件点一片，片名是目录名 |
| 加了一级玻片目录：`Wafer-1\2\PEQE.txt`、`Wafer-1\2-2\PEQE.txt` | `depth: 1`；`chip_name: dir_name`（`up: 1`）；`device_name.source: dir_name`、模板 `{text}@{chip}` | 一片 `Wafer-1`，器件名取器件点目录名；只打开其中一个器件点目录时，是同一片里的一个器件 |
| 器件点目录名共用标识：`W1-D1\PEQE.txt`、`W1-D2\PEQE.txt` | `depth: 1`；`chip_name: dir_name_parts`（`-` 第 0 段）；`device_name.source: dir_name` | 按标识合成一片，器件名是完整目录名 |
| 一个目录里平铺几个文件：`Wafer-1\D1.txt`、`Wafer-1\D2.txt` | 不用递归；`chip_name: dir_name`；`device_name.source: file_stem` | 一片 `Wafer-1`，器件名取文件名主干 |
| 每个器件点一个文件，文件名里带片名和编号：`A3\A3-R3-….csv`、`A3\A3-R4-….csv` | `depth: 1`；`files.name` 写名字规则；`chip_name: file_rule`；`site_number: file_rule`；器件名用 `{ "source": "constant", "template": "R{site}@{chip}" }` | 一个目录一片（`A3`），器件按编号入座。见示例 8 |
| 器件点目录名里同时有片名和编号：`W1-R1\PEQE.txt`、`W1-R2\PEQE.txt` | `depth: 1`；`files.dir_name` 写名字规则；`chip_name: dir_rule`；`site_number: dir_rule` | 取同一个片名的合成一片（`W1`），器件按编号入座 |

用"打开文件"打开单个数据文件时只用到名字这一半：片名、器件名取自它所在的目录，不涉及递归与合成。

### `device_kind`

`visible`（默认）或 `infrared`。只影响数据里的 `is_vis` 标记和导出表头的写法（亮度 cd/m² 或辐照度 W/sr/m²），不影响解析。

### `performance`——性能数据

```jsonc
{
  "grid": { "select": "by_index", "index": 0 },       // 可选，默认第 0 个网格
  "layout": { "type": "row_bands", "separator": { "type": "blank_line" } }, // 必填
  "record_axis": "along_rows",                        // 可选，默认 along_rows
  "header": { "offset": 0, "size": 1 },               // 可选，默认 0 / 1
  "data": { "skip_repeated_header": true },           // 可选
  "fields": { "locator": "by_index", "u": 1, "j": 3, "luminance": 5, "eqe": 6 }, // 必填
  "unit_scale": { "j": 1000 },                         // 可选。单位换算：读出的数值乘以对应的系数
  "transforms": ["clamp_nonneg", "eqe_gated_by_luminance"], // 可选
  "device_name": { "source": "block_first_cell", "template": "{text}@{chip}" }, // 必填
  "site_number": { "from": "rest_number" }            // 可选，默认 none
}
```

**`grid.select`**：`by_index` + `index` 用第 index 个网格（默认第 0 个）；`all` 用全部网格（只有 `layout = per_grid` 时允许）。

**`layout.type`**——器件怎么排：

| 写法 | 含义 | 必须同时给 |
| --- | --- | --- |
| `row_bands` | 器件上下堆叠：**首格为空的行是分隔行**，其余连续的行是一个器件块 | `separator: { "type": "blank_line", "trim": false }`，`trim` 为 true 时只含空白的文本格也算分隔行 |
| `column_bands` | 器件左右并排：从第 0 列起每 `band_width` 列是一个器件，只取完整落在网格内的列块 | `band_width`（大于 0） |
| `whole_grid` | 整个数据区就是一个器件 | — |
| `per_grid` | 每个网格（sheet / 节）是一个器件 | `grid.select = all` |

**`record_axis`**：`along_rows`（默认，一条记录占一行）或 `along_columns`（一条记录占一列：引擎先做逻辑转置，**其余配置全部按转置后的网格写**——原来的行号变成列号）。

**`header`**：`offset` 是表头之前的说明行数，`size` 是表头行数（默认 1）。数据区从第 `offset + size` 行开始。最后一个表头行用于按表头文字找字段、识别重复的表头行。

**`data`**——数据区的裁剪规则，都是可选项：

| 字段 | 说明 |
| --- | --- |
| `stop_keywords` | 文本数组。某一行里有单元格的文字**等于**其中之一（去首尾空白、不分大小写），数据区到这一行为止——表尾的统计行用它 |
| `skip_repeated_header` | 与最后一个表头行相同的行不算数据（行块布局里它们还是分隔行）——每个器件块上方各带一行表头的表用它 |
| `stop_at_non_numeric_first_cell` | 块内从"首格不是数值"的行起不算数据——**首格本身就是数据**（如电压）的表用它；器件名在首格的表不能开 |

**`fields`**——电压、电流密度、亮度、EQE 四个字段在哪一列，四个都要给，写法与 `locator` 一致：

- `"locator": "by_index"`（默认）：四个字段写列号。行块 / 整表 / 每网格布局里是网格内的列号；列块布局里是块内的列号；`along_columns` 时是转置后的列号（原表的行号）。
- `"locator": "by_header_text"`：四个字段写表头文字，取表头行里**含这段文字**的第一列（不分大小写、忽略首尾空白）。先看紧挨着器件块上方的行，再看最后一个表头行——所以每块各带表头、甚至各块列序不同也能读。一行里同时出现四个字段的关键字时，这一行按表头看待、不计入数据。
- 取不到数值的单元格按 0 读。

**`unit_scale`**——单位换算（可选）：读出的数值先乘以对应的系数，再做 `transforms`。四个字段 `u`、`j`、`luminance`、`eqe` 都可写，不写的是 1；系数必须是正数。LEData 的口径固定是电压 V、电流密度 mA/cm²、亮度 cd/m²、EQE %，配置负责把文件里的单位换到这个口径。常见的情况：

| 文件里的单位 | 写法 |
| --- | --- |
| EQE 是小数（`0.059`），不是百分数 | `"unit_scale": { "eqe": 100 }` |
| 电流密度是 A/cm² | `"unit_scale": { "j": 1000 }` |
| 电流密度是 µA/cm² | `"unit_scale": { "j": 0.001 }` |
| 电压是 mV | `"unit_scale": { "u": 0.001 }` |
| 亮度是 cd/dm² | `"unit_scale": { "luminance": 100 }` |

先看表头或设备软件里写的单位，再定系数；装好之前拿一个点手工核对一遍。除了单位换算，LEData 不做别的运算（例如由 J 和亮度算 EQE）。

**`transforms`**（可选，按列出顺序执行）：`clamp_nonneg`（J、亮度、EQE 的负值截成 0）、`eqe_gated_by_luminance`（亮度不大于 0 的点 EQE 记 0）。内置格式两个都用。

**`device_name`**——器件名怎么来：

| 字段 | 说明 |
| --- | --- |
| `source` | 必填，见下 |
| `strip_prefix` / `strip_chars` | 可选，二选一：去掉来源文本开头的这段文字，或去掉开头 n 个字符。剩下的文字是 `{text}` |
| `template` | 必填。占位符见下面"模板里的占位符" |
| `fallback` | 只有 `paired_grid_name` 用得到：该器件没有配对的光谱网格时的模板 |
| `up` | 只有 `dir_name` 用得到：取数据文件上 `up` 级目录的名字（默认 0，即所在目录） |

`source` 的取值：

| 值 | 来源文本 |
| --- | --- |
| `block_first_cell` | 器件块第一行数据的首格（必须是文本） |
| `own_grid_name` | 器件所在网格的名字（sheet 名 / 节标题）——每网格一个器件时用 |
| `paired_grid_name` | 与器件按序配对的光谱网格的名字（需要 `spectra.container` 是 `same_file_grids`，并给出 `fallback`） |
| `dir_name` | 数据文件所在目录的名字（`{ "source": "dir_name", "up": 1, … }` 取上一级目录）——一个目录一个器件时用 |
| `file_stem` | 数据文件自己的名字（主干）——一个目录里平铺几个文件、一个文件一个器件时用 |
| `constant` | 不取数据，直接套模板（可用 `{tag}`、`{chip}`、`{site}` 和命名组；编号由 `site_number` 自己取，如 `file_rule`） |

`dir_name`、`file_stem` 和其他来源一样，可以配 `strip_prefix` / `strip_chars`，再由 `site_number` 从剩下的文字里取编号（例如目录名 `D3` 去掉 `D` 得到 3，按号入座）。

**模板里的占位符**：

| 占位符 | 含义 |
| --- | --- |
| `{text}` | 处理后的来源文本 |
| `{tag}` | 槽位标签（`device_slots.tags`）。**按编号入座（`site_minus_1`）、或几个文件合成一片时，是器件最终所在槽位的标签**；单个文件按顺序入座时，是切出器件时的次序标签 |
| `{chip}` | 芯片名 |
| `{site}` | 器件编号 = 最终槽位号 + 1，始终是数字 |
| `{组名}` | 名字规则（`files.name`、`files.dir_name`）里其他命名组捕获到的内容，如 `{date}` |

不认识的占位符校验时报错，文案里列出可用的。

**`site_number`**——器件编号，决定器件落在哪个槽位（配合 `device_slots.mapping`）：

| 写法 | 含义 |
| --- | --- |
| `{ "from": "rest_char", "index": 0 }` | 去前缀后剩余文本的第 index 个字符，必须是数字（只能是一位数 0–9） |
| `{ "from": "rest_number" }` | 剩余文本整个是编号，十进制整数，可以多位（`Site12` → 12） |
| `{ "from": "order" }` | 按出现顺序：0、1、2…… |
| `{ "from": "file_rule" }` | `files.name` 规则里捕获的 `site` 组，十进制整数，可以多位 |
| `{ "from": "dir_rule" }` | `files.dir_name` 规则里捕获的 `site` 组。规则用在数据文件上哪一级目录的名字上：片名取自目录名（`dir_name`、`dir_name_parts`、`dir_rule`）时按它的 `up`；否则器件名取自目录名时按器件名的 `up`；都没有就是所在目录 |
| `{ "from": "none" }`（默认，可以不写） | 不取编号 |

编号与器件名**各自独立计算**：编号只看 `site_number`，器件名的来源是什么不影响。只有 `rest_char` / `rest_number` 要从器件名的来源文字里取，所以按编号入座（`site_minus_1`）的配置里，器件名来源不能是 `constant`（一定取不到，校验就拦下）；编号在文件名或目录名里时写 `file_rule` / `dir_rule`。按编号入座却有一个器件取不到编号，是致命错误，整个文件不读。

### `spectra`——光谱

可选。不写就没有光谱，性能数据照常读。光谱出问题（找不到文件、读不出、对不上）都只是**提示**，不算失败。

```jsonc
{
  "container": { "kind": "external_file", "reader": { "kind": "text", "delimiter": "," } }, // 光谱在哪
  "locate": { "strategy": "name_pattern", "stem_glob": "*Spectrum,{chip}" }, // 独立文件怎么找
  "axis": "rows_voltage",             // 行是什么
  "device_split": { "type": "per_row_group", "group_size": "voltage_points" }, // 怎么切给各器件
  "coordinate": { "axis_row": 0, "skip_fields": 1, "data_start_row": 1 }, // 坐标
  "window": [115, 770],               // 可选。波长窗口 [起, 止)
  "check": { "warnings": { "missing": "光谱文件缺失" } } // 可选。提示文案
}
```

**`container.kind`**——光谱在哪：

| 写法 | 含义 | 要求 |
| --- | --- | --- |
| `same_file_grids` + `from_index` | 同一个文件里，从第 `from_index` 个网格起每个网格一张光谱表，与器件按序配对 | 器件布局不能是 `per_grid` |
| `same_grid_region` + `start_row`、`start_column` | 与性能同一张网格里，从该坐标起的右下角区域（末尾整行、整列为空的不算）。每网格一个器件时各器件网格里各有一块；否则整块区域装着全部器件 | `layout = per_grid` 时 `device_split` 用 `per_grid`，否则用 `per_row_group` / `per_column_group` / `single` |
| `external_file` + `reader` | 独立的**文本**文件，用 `locate` 找。读取器分节且 `device_split = per_grid` 时一节一个器件，否则整个文件是一张表 | `reader.kind` 必须是 `text`；必须给 `locate` |
| `external_per_point` + `reader` | **每个电压点一个**文本文件（如 `P 3.00V.txt`），用 `locate` 找出全部文件，各文件按电压值对齐到器件的电压点上。每个文件是一张"只有一个电压点"的光谱表，`axis` / `coordinate` 的规则同上 | `reader.kind` 必须是 `text`；`locate.strategy` 是 `name_pattern`，通配里用 `<u>`（或正则里用 `(?<u>…)`）标出电压；性能布局是 `whole_grid`（一个文件一个器件）；不写 `device_split` |

**通配里的捕获 `<u>`**（只有 `external_per_point` 用）：`{stem}`、`{chip}` 是把数据文件的名字代进通配；`<u>` 反过来，是从光谱文件名里取出一个数字，它就是这个文件的电压。`"stem_glob": "P*<u>V"` 匹配 `P 3.00V`、`P10.00V`，电压取 3、10。通配照设备实际起的文件名写：不变的部分（字母、空格）照写，会变的部分用 `*`；`<u>` 处不是数字的文件不算。`<`、`>` 在 Windows 文件名里非法，不会和字面文字混淆。多个文件的电压按**数值**归到最接近的电压点上，不受文件名排序的影响。

**正则写法 `stem_regex`**：通配写不出文件名的规律时用它（与 `stem_glob` 二选一），口径同"名字规则"——对整段主干匹配、区分大小写；`{stem}`、`{chip}` 按字面代入，代入内容里的正则符号不算数。逐点光谱把电压标在 `u` 组里：`"stem_regex": "P ?(?<u>[0-9.]+)V"`。两种写法读出的结果相同（示例 7 两种写法都给了）。

**`locate`**（`external_file`、`external_per_point` 需要）——在数据文件所在目录里找：

| 字段 | 说明 |
| --- | --- |
| `strategy` + `stem_glob` | `name_pattern`：按文件名主干匹配通配，`{stem}` 是数据文件的主干、`{chip}` 是芯片名（与 `stem_regex` 二选一）。`external_file` 下多个匹配取文件名排序后的第一个；`external_per_point` 下全部都要 |
| `strategy` + `stem_regex` | `name_pattern`：按文件名主干匹配一条正则（与 `stem_glob` 二选一），写法见"名字规则"；`{stem}`、`{chip}` 同样按字面代入。匹配到多个、全部都要的规则同上一行 |
| `strategy` + `extensions` | `same_stem`：与数据文件同主干、扩展名不同的文件。必须给 `extensions` |
| `extensions` | 可选。光谱文件的扩展名，`name_pattern` 下为空表示不限 |

**`align`**（可选，写出来让配置显式）：`device` 只有 `order`——器件与光谱表按顺序配对；`voltage` 写 `order`（默认，按顺序）或 `by_u_value`（按电压值，只有 `external_per_point` 用，也是它的默认值，不必写）。按电压值对齐时的容差：默认是相邻电压点最小间距的一半，可用 `tolerance` 改（单位 V）；不足 2 个电压点、或各电压点都挤在一处时等于要求相等。

**`axis`** 与 **`coordinate`**——表里行是什么：

| `axis` | 行的含义 | 必须给 | 数据范围 |
| --- | --- | --- | --- |
| `rows_voltage`（默认） | 行 = 电压点，列 = 波长 | `coordinate.axis_row`：波长轴所在的行 | 波长轴从该行的第 `skip_fields` 列起；数据从第 `data_start_row` 行起 |
| `rows_wavelength` | 行 = 波长点，列 = 电压点 | `coordinate.axis_column`：波长轴所在的列 | 波长取该列；强度从第 `skip_fields` 列起；数据从第 `data_start_row` 行起 |

**`device_split`**——表怎么切给各器件：

| `type` | 含义 | 要求 |
| --- | --- | --- |
| `per_grid`（默认） | 每个光谱网格（或文本的一节）是一个器件 | — |
| `per_row_group` | 每个器件占连续若干行 | `rows_voltage`；必须给 `group_size` |
| `per_column_group` | 每个器件占连续若干列 | `rows_wavelength`；必须给 `group_size` |
| `single` | 整张表是一个器件 | — |

`group_size`：`"voltage_points"`（每组的行 / 列数 = 该器件的电压点数）或一个数字。

一器件一张表时：行数以第一张非空表为准，矮的补 0、高的截断；器件没有配对的表时该器件没有光谱。全部器件共一张表时会核对结构：波长轴非空、行（或列）数等于"器件数 × 每器件点数"、波长点数够 `window`——对不上就整份按"不匹配"处理（全部器件没有光谱），性能数据不受影响。

逐点光谱文件（`external_per_point`）：每个器件的光谱行与它的电压点一一对应。某个电压点在容差内没有文件时，那一行留 0，并提示有几个电压点缺文件；一个文件都没有时按"缺失"处理，读不出、结构不对的文件按"读不出""不匹配"处理（各只提示一次）。波长轴以第一个读出的文件为准，各文件长短不一时短的补 0、长的截断。**读过的光谱文件算附属文件**：打开文件夹时不会再把它们当成主数据文件去试别的配置。

**`window`**：`[起, 止)`，对波长轴取的下标范围，输出只保留这一段；不足时取到末尾。

**`check.warnings`**：三种提示的文案 `missing`、`mismatch`、`unreadable`（`unreadable` 没给时与 `missing` 同文案）。`check.rows_equal: "devices_times_points"` 只是写出来让配置显式，引擎始终做这项核对；逐点光谱文件用不到它。

### `device_slots`——槽位

```jsonc
{ "count": 8, "mapping": "site_minus_1", "tags": "letters" }
```

| 字段 | 说明 |
| --- | --- |
| `count` | 槽位数（一个数字），或 `"derive_blocks"`（默认，器件数 = 切出的块数） |
| `mapping` | `order`（默认）：第 i 个器件放第 i 个槽位；`site_minus_1`：槽位 = 编号 − 1，编号跳号时中间的槽位为空。**用 `site_minus_1` 就必须给 `site_number`** |
| `tags` | 槽位标签，用在器件名的 `{tag}` 里：`letters`（默认，A、B、…）、`numbers`（1、2、…） |

器件多于槽位数时多出的跳过并提示；`site_minus_1` 下两个器件编号相同、或有一个器件取不到编号，是致命错误，整个文件不读。

### `empty_filter`——空器件

- `absent_by_layout`（默认）：切出来的块一律算器件，哪怕数据全是 0。
- `filter_no_valid_point`：没有"电压 > 0 且亮度 > 0"的点的器件不算器件，不占槽位。

### `variants`——同一格式的几种变体

同一份配置覆盖几种略有差异的文件时用：`when` 的条件（写法同 `match`）对第一个性能网格成立的**第一条**变体生效，覆盖下面给出的字段。

```jsonc
{
  "when": { "grid_width": 88 },
  "device_kind": "infrared",
  "performance": {
    "layout": { "band_width": 11 },
    "fields": { "u": 0, "j": 7, "luminance": 6, "eqe": 5 },
    "device_name": { "source": "constant", "template": "{tag}@{chip}" },
    "site_number": { "from": "order" }
  },
  "spectra": { "coordinate": { "axis_row": 0 }, "window": [115, 770] }
}
```

`performance.layout` 只能改 `band_width`、`separator`；`performance.fields` 四个字段要写全（`locator` 可省略，沿用基础配置）；`performance.device_name` 整个替换；`spectra` 只能改 `coordinate`、`window`。

### 组合约束清单

配置校验会报的错（`字段路径：原因`），写配置前过一遍：

| 字段路径 | 要求 |
| --- | --- |
| `reader.delimiter` | 分列方式不能为空 |
| `reader.numbers` | 小数点是逗号时，千分位分隔符不能再是逗号 |
| `match` | `fields` 按列号定位（`by_index`）时必须写 `grid_width` 或 `header_text` 其一 |
| `match.header_text`、`variants[].when.header_text` | 表头文字不能是空的或只有空白 |
| `files.name`、`files.dir_name` | 正则表达式要能编译 |
| `chip_name` | `file_rule` 需要 `files.name` 的规则里有叫 `chip` 的捕获组；`dir_rule` 需要 `files.dir_name` 的规则里有 |
| `performance.layout.band_width` | `column_bands` 必须指定大于 0 的列块宽度 |
| `performance.layout.separator` | `row_bands` 必须指定块分隔方式 |
| `performance.grid` | `layout = per_grid` 必须配 `grid.select = all`，反之亦然 |
| `performance.device_name` | `strip_prefix` 与 `strip_chars` 只能指定其中一个 |
| `performance.device_name` | `source = constant` 用不到 `strip_prefix` / `strip_chars` |
| `performance.device_name.up` | 只有 `source = dir_name` 用得到 |
| `performance.device_name.template` | 占位符只能是 `{text}`、`{tag}`、`{chip}`、`{site}` 和名字规则里的命名组 |
| `performance.device_name.source` | `paired_grid_name` 需要 `spectra.container` 为 `same_file_grids` |
| `performance.device_name.fallback` | `source = paired_grid_name` 时必须给出；其他来源不能给 |
| `performance.fields` | `by_index` 时四个字段都要写列号；`by_header_text` 时都要写表头文字 |
| `performance.header` | `by_header_text` 需要至少一行表头（`size` 不能为 0）；写了 `match.header_text` 时也是 |
| `performance.unit_scale.u` / `.j` / `.luminance` / `.eqe` | 换算系数必须是有限的正数 |
| `performance.site_number` | `file_rule` / `dir_rule` 需要对应规则里有叫 `site` 的捕获组；`device_slots.mapping = site_minus_1` 且 `device_name.source = constant` 时不能是 `rest_char` / `rest_number` |
| `device_slots.mapping` | `site_minus_1` 需要 `site_number` 给出编号（`rest_char`、`rest_number`、`file_rule`、`dir_rule`） |
| `spectra.container` | `layout = per_grid` 时光谱不能再取自 `same_file_grids`，改用 `same_grid_region` 或 `external_file` |
| `spectra.container` | `external_per_point` 只支持 `layout = whole_grid`（一个文件一个器件）的性能布局 |
| `spectra.container.reader` | `external_file`、`external_per_point` 里只能放文本读取器（`kind = text`） |
| `spectra.locate` | `external_file`、`external_per_point` 必须给 `locate` |
| `spectra.locate` | `name_pattern` 下 `stem_glob`（通配）与 `stem_regex`（正则）二选一，必须给一个 |
| `spectra.locate.stem_glob` | `external_per_point` 的通配里要有且只有一个 `<u>`，别的 `<…>` 占位符不认识 |
| `spectra.locate.stem_regex` | 正则表达式要能编译；`external_per_point` 的正则里要有 `u` 捕获组 |
| `spectra.locate.extensions` | `same_stem` 必须给 `extensions` |
| `spectra.container.reader.sections` | 光谱按 `per_grid` 切分时读取器要能分节 |
| `spectra.device_split` | `same_grid_region`：`per_grid` 布局用 `per_grid`，否则用 `per_row_group` / `per_column_group` / `single`；`external_per_point` 不能写 |
| `spectra.coordinate.axis_row` | `rows_voltage` 必须给 |
| `spectra.coordinate.axis_column` | `rows_wavelength` 必须给 |
| `spectra.device_split` | `per_column_group` 要 `axis = rows_wavelength`；`per_row_group` 要 `axis = rows_voltage` |
| `spectra.device_split.group_size` | `per_row_group` / `per_column_group` 必须给 |
| `spectra.window` | 终点不能小于起点 |
| `spectra.check.rows_equal` | `external_per_point` 不能写 |
| `spectra.align.device` | 只能写 `order` |
| `spectra.align.voltage` | `by_u_value` 只用于 `external_per_point`，它也不能写 `order` |
| `spectra.align.tolerance` | 只有 `external_per_point` 用得到；必须是有限的正数（V） |

## 完整示例

标 `json` 的是完整配置，标 `jsonc` 的是片段。示例 4–6 是内置配置，它们的 `*.xlsx`、`*.txt` 是软件自带、排在最前面验过的范围；用户配置不要照抄这种宽范围，按"适配流程"③ 第 2 步写窄。

### 示例 1：起步模板（文本文件、行块、按表头文字定位）

每个器件一块、空行分隔、块的第一列是器件名 `D1`、`D2`……（编号是名字去掉 `D`），没有光谱。这台设备的文件名是 `JV-<片子名>.csv`，样例存成 `JV-c1.csv`：

```csv
Device,Voltage(V),Current(mA),Luminance(cd/m2),EQE(%)
D1,0.0,0.0,0.0,0.0
D1,1.0,0.01,0.0,0.0
D1,2.0,0.05,0.2,0.5
D1,3.0,0.20,2.0,3.1

D2,0.0,0.0,0.0,0.0
D2,1.0,0.01,0.0,0.0
D2,2.0,0.06,0.3,0.6
D2,3.0,0.25,2.5,3.5
```

```json
{
  "name": "my-device",
  "files": { "include": ["JV-*.csv"] },
  "reader": { "kind": "text", "delimiter": ",", "encoding": "auto" },
  "match": { "grid_width": 5 },
  "chip_name": { "source": "file_stem" },
  "performance": {
    "layout": { "type": "row_bands", "separator": { "type": "blank_line" } },
    "header": { "offset": 0, "size": 1 },
    "fields": { "locator": "by_header_text", "u": "Voltage", "j": "Current", "luminance": "Luminance", "eqe": "EQE" },
    "device_name": { "source": "block_first_cell", "strip_prefix": "D", "template": "{text}@{chip}" },
    "site_number": { "from": "rest_number" }
  },
  "device_slots": { "count": 8, "mapping": "site_minus_1", "tags": "letters" }
}
```

读出来：片子 `JV-c1`，器件 `1@JV-c1`（槽位 0）、`2@JV-c1`（槽位 1），各 4 个点。`files.include` 写 `JV-*.csv` 而不是 `*.csv`，别的软件导出的 csv 不会被这份配置碰。

### 示例 2：电子表格、行块、按列号定位

文件名形如 `demo-c1.xlsx`。第一个 sheet：第 1 行是表头 `Device | V | I | J | P | L | EQE`，之后每个器件占若干行、块之间空一行；每行一个电压点。没有光谱。

```json
{
  "name": "demo",
  "files": { "include": ["demo-*.xlsx"] },
  "reader": { "kind": "spreadsheet" },
  "match": { "grid_width": 7 },
  "chip_name": { "source": "file_stem" },
  "performance": {
    "layout": { "type": "row_bands", "separator": { "type": "blank_line" } },
    "header": { "offset": 0, "size": 1 },
    "fields": { "locator": "by_index", "u": 1, "j": 3, "luminance": 5, "eqe": 6 },
    "device_name": { "source": "block_first_cell", "strip_prefix": "D", "template": "T{text}@{chip}" },
    "site_number": { "from": "rest_number" }
  },
  "device_slots": { "count": 4, "mapping": "site_minus_1", "tags": "letters" }
}
```

### 示例 3：反例——两样去前缀的写法同时给了

`strip_prefix` 与 `strip_chars` 只能指定其中一个，校验直接报错：

<!-- invalid -->
```json
{
  "name": "bad-strip",
  "files": { "include": ["bad-*.csv"] },
  "reader": { "kind": "text", "delimiter": "," },
  "performance": {
    "layout": { "type": "row_bands", "separator": { "type": "blank_line" } },
    "fields": { "u": 1, "j": 2, "luminance": 3, "eqe": 4 },
    "device_name": { "source": "block_first_cell", "strip_prefix": "D", "strip_chars": 1, "template": "{text}@{chip}" }
  }
}
```

```bat
> ledata-cli.exe --config bad-strip.json
配置文件 bad-strip.json 不合法：performance.device_name：strip_prefix 与 strip_chars 只能指定其中一个
```

### 示例 4：内置 `xpqy-columnbands`（左右并排，光谱在同文件的其他 sheet）

一个文件多个 sheet：第 1 个 sheet 里器件左右并排（可见器件每个 40 列，红外器件每个 11 列），之后的 sheet 每个器件一张光谱表（行 = 波长点）。

```json
{
  "name": "xpqy-columnbands",
  "files": { "include": ["*.xlsx", "*.xls", "*.xlsm", "*.xlsb", "*.ods"] },
  "reader": { "kind": "spreadsheet" },
  "match": { "min_rows": 2, "grid_width": [320, 88] },
  "chip_name": { "source": "file_stem" },
  "device_kind": "visible",
  "performance": {
    "grid": { "select": "by_index", "index": 0 },
    "layout": { "type": "column_bands", "band_width": 40 },
    "record_axis": "along_rows",
    "header": { "offset": 0, "size": 2 },
    "fields": { "locator": "by_index", "u": 0, "j": 2, "luminance": 3, "eqe": 4 },
    "transforms": ["clamp_nonneg", "eqe_gated_by_luminance"],
    "device_name": { "source": "paired_grid_name", "strip_chars": 4, "template": "{text}@{chip}", "fallback": "{tag}@{chip}" },
    "site_number": { "from": "order" }
  },
  "spectra": {
    "container": { "kind": "same_file_grids", "from_index": 1 },
    "axis": "rows_wavelength",
    "device_split": { "type": "per_grid" },
    "align": { "device": "order", "voltage": "order" },
    "coordinate": { "axis_column": 0, "skip_fields": 1, "data_start_row": 1 },
    "check": { "warnings": { "missing": "光谱数据缺失" } }
  },
  "device_slots": { "count": "derive_blocks", "mapping": "order", "tags": "letters" },
  "empty_filter": "filter_no_valid_point",
  "variants": [
    {
      "when": { "grid_width": 88 },
      "device_kind": "infrared",
      "performance": {
        "layout": { "band_width": 11 },
        "fields": { "u": 0, "j": 7, "luminance": 6, "eqe": 5 }
      }
    }
  ]
}
```

### 示例 5：内置 `xpqy-rowblocks`（上下堆叠，光谱是独立的 CSV）

新格式：文件名形如 `日期 时间,Data,芯片名.xlsx`，一个 sheet，器件上下堆叠、空行分隔；光谱在同目录的 `日期 时间,VASpectrum,芯片名.csv`，每个器件占连续若干行（行 = 电压点）。

```json
{
  "name": "xpqy-rowblocks",
  "files": { "include": ["*.xlsx", "*.xls", "*.xlsm", "*.xlsb", "*.ods"] },
  "reader": { "kind": "spreadsheet" },
  "match": { "min_rows": 2, "header_text": ["VOLT", "EQE"] },
  "chip_name": { "source": "filename_parts", "separator": ",", "index": 2 },
  "device_kind": "visible",
  "performance": {
    "grid": { "select": "by_index", "index": 0 },
    "layout": { "type": "row_bands", "separator": { "type": "blank_line", "trim": false } },
    "record_axis": "along_rows",
    "header": { "offset": 0, "size": 1 },
    "fields": { "locator": "by_index", "u": 1, "j": 3, "luminance": 5, "eqe": 6 },
    "transforms": ["clamp_nonneg", "eqe_gated_by_luminance"],
    "device_name": { "source": "block_first_cell", "strip_chars": 4, "template": "S{text}@{chip}" },
    "site_number": { "from": "rest_char", "index": 0 }
  },
  "spectra": {
    "container": {
      "kind": "external_file",
      "reader": { "kind": "text", "delimiter": ",", "encoding": "utf8" }
    },
    "locate": { "strategy": "name_pattern", "stem_glob": "*VASpectrum,{chip}", "scope": "same_dir" },
    "axis": "rows_voltage",
    "device_split": { "type": "per_row_group", "group_size": "voltage_points" },
    "align": { "device": "order", "voltage": "order" },
    "coordinate": { "axis_row": 0, "skip_fields": 2, "data_start_row": 1 },
    "window": [115, 770],
    "check": {
      "rows_equal": "devices_times_points",
      "warnings": { "missing": "光谱文件缺失", "mismatch": "光谱文件不匹配", "unreadable": "光谱文件缺失" }
    }
  },
  "device_slots": { "count": 8, "mapping": "site_minus_1", "tags": "letters" },
  "empty_filter": "absent_by_layout"
}
```

### 示例 6：内置 `text-tsv`（文本参考格式）

`.txt` / `.tsv`，制表符分隔，开头 2 行说明、`#` 起头的注释；器件上下堆叠、空行分隔，块的第一列是 `Device-1` 这样的名字；光谱是同目录的 `<文件名主干>_spc.csv`（行 = 波长点，每个器件占若干列）。

```json
{
  "name": "text-tsv",
  "files": { "include": ["*.txt", "*.tsv"] },
  "reader": { "kind": "text", "delimiter": "\t", "encoding": "auto", "skip_lines": 2, "comment_prefix": "#", "numbers": { "trim": true } },
  "match": { "min_rows": 3 },
  "chip_name": { "source": "file_stem" },
  "device_kind": "visible",
  "performance": {
    "grid": { "select": "by_index", "index": 0 },
    "layout": { "type": "row_bands", "separator": { "type": "blank_line" } },
    "record_axis": "along_rows",
    "header": { "offset": 0, "size": 1 },
    "data": { "skip_repeated_header": true },
    "fields": { "locator": "by_header_text", "u": "Voltage", "j": "J", "luminance": "Luminance", "eqe": "EQE" },
    "transforms": ["clamp_nonneg", "eqe_gated_by_luminance"],
    "device_name": { "source": "block_first_cell", "strip_prefix": "Device-", "template": "D{text}@{chip}" },
    "site_number": { "from": "order" }
  },
  "spectra": {
    "container": { "kind": "external_file", "reader": { "kind": "text", "delimiter": ",", "encoding": "auto", "numbers": { "trim": true } } },
    "locate": { "strategy": "name_pattern", "stem_glob": "{stem}_spc", "extensions": ["csv"] },
    "axis": "rows_wavelength",
    "device_split": { "type": "per_column_group", "group_size": "voltage_points" },
    "coordinate": { "axis_column": 0, "skip_fields": 1, "data_start_row": 1 },
    "check": {
      "rows_equal": "devices_times_points",
      "warnings": { "missing": "光谱文件缺失", "mismatch": "光谱文件不匹配", "unreadable": "光谱文件无法解码" }
    }
  },
  "device_slots": { "count": "derive_blocks", "mapping": "order", "tags": "numbers" },
  "empty_filter": "filter_no_valid_point"
}
```

### 示例 7：每个器件一个目录，光谱每个电压一个文件（目录层级 + 逐点光谱 + 单位换算）

一类常见的数据组织：玻片目录下每个器件点一个子目录，里面是性能数据 `PEQE.txt`（制表符、首行表头），以及每个电压一个光谱文件 `P 3.00V.txt`（10 V 起没有那个空格，如 `P10.00V.txt`；首行是色度信息，之后每行"波长<TAB>强度"）。性能表的电流密度是 A/cm²。

性能文件 `Wafer-1\D1\PEQE.txt`（片段）：

```tsv
器件电压(V)	电流密度(A/cm2)	亮度(cd/m2)	外量子效率(%)	CIEx	CIEy	CCT(K)	CRI
0	0	0	0	0	0	0	0
1	0.001	10	2.5	0.3	0.3	3000	60
2	0.002	20	3.5	0.3	0.3	3000	60
```

光谱文件 `P 1.00V.txt`（片段）：

```txt
CIEx:0.3	CIEy:0.3	CCT:3000	CRI:60		EQE: 2.5
380	0.1
381	0.12
```

打开 `Wafer-1` 这一层时的配置：

```json
{
  "name": "peqe-per-point",
  "files": { "include": ["PEQE.txt"], "depth": 1 },
  "reader": { "kind": "text", "delimiter": "\t", "encoding": "auto", "numbers": { "trim": true } },
  "match": { "grid_width": 8 },
  "chip_name": { "source": "dir_name", "up": 1 },
  "performance": {
    "layout": { "type": "whole_grid" },
    "header": { "offset": 0, "size": 1 },
    "fields": { "u": 0, "j": 1, "luminance": 2, "eqe": 3 },
    "unit_scale": { "j": 1000 },
    "transforms": ["clamp_nonneg", "eqe_gated_by_luminance"],
    "device_name": { "source": "dir_name", "template": "{text}@{chip}" }
  },
  "spectra": {
    "container": { "kind": "external_per_point", "reader": { "kind": "text", "delimiter": "\t", "encoding": "auto", "skip_lines": 1 } },
    "locate": { "strategy": "name_pattern", "stem_glob": "P*<u>V", "extensions": ["txt"] },
    "axis": "rows_wavelength",
    "coordinate": { "axis_column": 0, "skip_fields": 1 }
  },
  "device_slots": { "count": "derive_blocks", "mapping": "order", "tags": "letters" },
  "empty_filter": "absent_by_layout"
}
```

结果：一片 `Wafer-1`，器件名取自目录名（`D1@Wafer-1`、`D2@Wafer-1`…）；每个器件的光谱行与它的电压点一一对应，拖到 1 V 看到的就是 `P 1.00V.txt`；电流密度换算成了 mA/cm²。只想让每个器件点各成一片时，把 `chip_name` 改成 `{ "source": "dir_name" }`、器件名改用 `{ "source": "constant", "template": "{tag}@{chip}" }`。几个器件点里有的没有光谱文件，会提示"`PEQE` 光谱文件缺失"，性能数据照常读。

光谱定位也可以用正则写：把 `locate` 那一行换成下面这样，读出的结果相同。正则还能写出通配写不出的限制——这里 `P` 后面至多一个空格、电压不带负号（通配 `P*<u>V` 连 `P-3.00V` 这种也认）：

```jsonc
"locate": { "strategy": "name_pattern", "stem_regex": "P ?(?<u>[0-9.]+)V", "extensions": ["txt"] }
```

### 示例 8：片名和编号都在文件名里，每个器件一个光谱文件（名字规则 + 正则定位光谱）

另一类常见的数据组织：片子一个目录，每个器件点一个性能文件，文件名是 `片名-R编号-日期-时间`；每个器件另有一个光谱文件，多一个 `-power` 后缀，各电压的光谱已汇总在里面。通配写不出"不以 `-power` 结尾"，片名、编号也只能靠规则取。

性能文件 `A3\A3-R3-261217-171034.csv`（片段，共 16 列）：

```csv
Index,Time,Source Mode,Setpoint,Unit,Voltage(V),Current(mA),Current Density(mA/cm2),Radiant Flux(uW),Peak Intensity(counts),Peak Wavelength(nm),Luminance(cd/m2),Radiance(W/(sr.m2)),EQE(%),CE(cd/A),"Chromaticity(x,y)"
1,2026-12-17 17:10:01.054,Voltage,0.000,V,0.000000,0.000000,-0.000002274,0.000,1,0.000,0.000,0.000,0.000,0.000,"0.000, 0.000"
31,2026-12-17 17:10:10.804,Voltage,3.000,V,3.000000,0.000010,0.000146000,0.010,1,520.000,5.100,0.000,0.200,2.400,"0.206, 0.393"
61,2026-12-17 17:10:20.804,Voltage,6.000,V,6.000000,0.010000,0.146000000,10.000,1,520.000,1177.398,2.434,1.016,2.434,"0.206, 0.393"
```

光谱文件 `A3\A3-R3-261217-171034-power.csv`（片段：首行是各电压点的表头，之后每行"波长,各电压点的强度"）：

```text
,0.00,3.00,6.00
380.028415932595,0.000,0.051,0.672
381.650599546444,0.000,0.053,0.681
383.390579363725,0.000,0.055,0.690
```

打开片子目录的上一级时的配置：

```json
{
  "name": "rpoint-power",
  "files": { "include": ["*.csv"], "name": "(?<chip>[A-Za-z]+[0-9]+)-R(?<site>[0-9]+)-[0-9]{6}-[0-9]{6}", "depth": 1 },
  "reader": { "kind": "text", "delimiter": ",", "encoding": "auto" },
  "match": { "grid_width": 16, "header_text": ["Voltage", "EQE"] },
  "chip_name": { "source": "file_rule" },
  "device_kind": "visible",
  "performance": {
    "layout": { "type": "whole_grid" },
    "header": { "offset": 0, "size": 1 },
    "fields": { "locator": "by_index", "u": 5, "j": 7, "luminance": 11, "eqe": 13 },
    "transforms": ["clamp_nonneg", "eqe_gated_by_luminance"],
    "device_name": { "source": "constant", "template": "R{site}@{chip}" },
    "site_number": { "from": "file_rule" }
  },
  "spectra": {
    "container": { "kind": "external_file", "reader": { "kind": "text", "delimiter": ",", "encoding": "auto" } },
    "locate": { "strategy": "name_pattern", "stem_regex": "{stem}-power", "extensions": ["csv"] },
    "axis": "rows_wavelength",
    "device_split": { "type": "single" },
    "coordinate": { "axis_column": 0, "skip_fields": 1, "data_start_row": 1 }
  },
  "device_slots": { "count": 8, "mapping": "site_minus_1", "tags": "numbers" },
  "empty_filter": "absent_by_layout"
}
```

结果：同一个片子目录里的文件合成一片，片名 `A3`；器件按编号入座，`R3` 在 2 号槽、名字是 `R3@A3`，缺的点槽位为空；`R3` 的光谱取自 `A3-R3-261217-171034-power.csv`，三行对应 0、3、6 V 三个电压点；0 V 那一行的负电流密度被 `clamp_nonneg` 截成 0。`-power`、`-sd` 文件对不上 `files.name`，不是数据文件（所以 `include` 可以放心写 `*.csv`）；没有光谱文件的器件提示"… 光谱文件缺失"，性能数据照常读。片名是 3 个字符、编号是两位数（`B11-R10`）都不用改配置；编号超出槽位数的器件跳过并提示。单独打开一个性能文件时读出它那一片和它自己的光谱。

## 做不到的事

现阶段配置表达不了、遇到了要**如实告诉用户、不硬凑配置**的：

- **由别的量计算**：只做单位换算（`unit_scale`），不做运算（例如由 J 和亮度算 EQE）。
- **按正则分节 / 分隔**：器件块之间只认"首格为空"的行（以及重复的表头行）。
- **每个器件一个 sheet、光谱又在同文件的其他 sheet**：`per_grid` 布局不能配 `same_file_grids`。
- **光谱文件是电子表格**：独立的光谱文件只支持文本。
- **逐点光谱的别的形态**：每个电压一个文件（`external_per_point`）只支持一个文件一个器件、电压写在文件名里（通配或正则都行）。一个文件里装着多个器件的同电压光谱（文件名里要带器件名），或者电压只写在文件内容里，都读不了——遇到时如实告诉用户：性能数据可以适配，光谱暂时读不了。
- **一个性能文件里多个器件、每个器件各一个光谱文件**（性能文件的主干是片名，光谱文件名里带着器件编号，如 `A1-power-R3.csv`、`A1-power-R4.csv`）：`locate` 匹配到多个文件时只取排序后的第一个，没法按编号把文件配给各个器件，其余器件拿不到光谱。遇到时如实告诉用户：性能数据可以适配，光谱暂时读不了。
- **移动或改名用户的原始数据**：不要替用户做。目录组织和片名对不上时（例如每个器件一个子目录、片名却只能取自文件名），先说明几种写法，由用户决定要不要调整目录。
- **多行合并的表头**：按表头文字找字段只看一行（紧挨块上方的行，或最后一个表头行）。
- **合并单元格**：只有左上角那一格有值。
- **任意的行筛选、重采样、平滑**：只有"配置规范"里列出的那几条数据规则。

## 报错对照

### `--debug` 里的步骤

`停在「…」` 里的词是解析停下的那一步，顺序就是解析的顺序：

| 步骤 | 这一步在做什么 | 停在这里时先看什么 |
| --- | --- | --- |
| 读取 | 把文件读成网格（打开工作簿，或解码、分列） | 文件是否损坏；扩展名与读取器是否对得上；文本的编码 <!-- Stage::Read --> |
| 选网格 | 取配置要的那个 sheet / 节 | `grid.index`、文件里网格的个数 <!-- Stage::Grid --> |
| 格式识别 | `match` 预筛、变体覆盖 | `match` 的行数 / 列宽要求 <!-- Stage::Match --> |
| 芯片名 | 从文件名或目录名取芯片名 | `chip_name` 的分隔符与段序号；取自目录名时看 `up` <!-- Stage::ChipName --> |
| 数据区与块切分 | 表头之后是数据区，再切成器件块 | `header`、`layout`、`data` 规则 <!-- Stage::Layout --> |
| 器件命名 | 取器件名、去前缀、套模板 | `device_name` <!-- Stage::DeviceName --> |
| 编号 | 从器件名里取编号 | `site_number` <!-- Stage::SiteNumber --> |
| 字段定位 | 找到 U / J / 亮度 / EQE 四列 | `fields`、表头文字、列号 <!-- Stage::Fields --> |
| 光谱 | 光谱容器的配置（配置校验已拦下，正常走不到） | `spectra` <!-- Stage::Spectra --> |
| 槽位 | 器件放进槽位 | 编号是否重复、`device_slots.count` <!-- Stage::Slots --> |
| 配置 | 内置配置目录或配置目录里有配置加载失败。不是停点，只出现在 `--list-formats` 和提示里 | 配置文件本身 <!-- Stage::Config --> |

### 停点

"这份配置不适用于这个文件"的原因。`{…}` 处是具体的值。

| 报错原文 | 含义 | 改法 |
| --- | --- | --- |
| `电子表格打不开：…`、`文本不是合法的 GBK 编码`、`文件读不出来：…` | 文件读不出来 | 扩展名与读取器不符（如 xlsx 配成了 text）；文本改 `encoding`；文件损坏则请用户重新导出 <!-- Stop::Unreadable --> |
| `配置要的第 {n} 个网格不存在（文件里共 {m} 个）` | `grid.index` 超出网格个数 | 改 `index`（从 0 起）；文本文件检查 `reader.sections` <!-- Stop::GridMissing --> |
| `match.min_rows：表格只有 {n} 行，少于要求的 {m} 行`、`match.grid_width：表格宽度为 {n} 列，不在要求的范围内` | 表格特征不符 | 放宽或改对 `match` |
| `match.header_text：最后一个表头行里找不到 "{x}"` | 表头行里没有这段文字（看的是 `header` 指定的最后一个表头行；每个器件块各带表头的格式看的是第一行表头） | 照样例原文改关键字；表头不在第一行时检查 `header.offset` <!-- Stop::MatchRejected --> |
| 一条配置校验的文案（如 `performance.fields：by_index 时四个字段都要写列号`） | 变体的补丁让配置不合法 | 按文案改 `variants` 里的字段 <!-- Stop::VariantInvalid -->
| `文件名主干 "{x}" 不符合 files.name 的规则`、`目录名 "{x}" 不符合 files.dir_name 的规则` | 文件名主干 / 目录名对不上配置的名字规则（规则要对整段名字匹配） | 改 `files.name` / `files.dir_name` 的正则表达式 <!-- Stop::NameRuleRejected -->
| `文件名主干 "{x}" 对上了规则，但没有取到叫 {组} 的一组（规则里这一组不能是可选的）` | 名字对上了规则，但片名 / 编号要用的那一组这次没有取到（规则里写成了可选） | 把这一组改成必选的写法 <!-- Stop::RuleGroupMissing --> |
| `文件名主干按 "," 切不出第 {n} 段` | 文件名里没有这一段 | 改 `chip_name` 的 `separator` / `index` <!-- Stop::ChipNamePartMissing --> |
| `取不到数据文件所在目录的名字（…）`、`取不到数据文件上 {n} 级目录的名字（…）` | 片名取自目录名，但文件在盘符根目录下，或往上不够那么多级 | 改 `chip_name` 的 `up`，或换一种来源 <!-- Stop::ChipDirMissing --> |
| `所在目录按 "-" 切不出第 {n} 段`、`上 {n} 级目录按 "-" 切不出第 {m} 段` | 目录名里没有这一段 | 改 `chip_name` 的 `separator` / `index` <!-- Stop::DirNamePartMissing --> |
| `表头之后没有数据行（表头 {n} 行，表格只有 {m} 行）`、`表头的偏移与行数加起来溢出了` | `header.offset + size` 太大 | 改 `header` <!-- Stop::HeaderBeyondGrid --> |
| `数据区共 {n} 行，没有切出任何器件块` | 数据区是空的，或全是分隔行、被规则裁空了 | `layout` 的分隔方式、`separator.trim`、`data` 规则、`header` <!-- Stop::NoBlocks --> |
| `布局缺少必要参数（列块宽度或块分隔方式）` | 配置校验已拦下，正常走不到 | 补 `band_width` / `separator` <!-- Stop::LayoutIncomplete --> |
| `第 {n} 个器件块的首格不是文字（第 {r} 行第 {c} 列）` | `block_first_cell` 取到的格不是文本（空、数字、日期） | 块切分错了，或换一种 `source` <!-- Stop::NameCellNotText --> |
| `器件名 "{x}" 不以 "{p}" 开头` | `strip_prefix` 与实际器件名不符 | 按样例原文改，或改用 `strip_chars` <!-- Stop::NamePrefixMissing --> |
| `器件名 "{x}" 不足 {n} 个字符` | `strip_chars` 比器件名还长 | 改 `strip_chars` <!-- Stop::NameTooShort --> |
| `配置用网格名作器件名，但网格没有名字` | 用了 `own_grid_name` / `paired_grid_name`，网格却没有名字（如文本没分节） | 换一种 `source`，或给读取器配 `sections` <!-- Stop::GridUnnamed --> |
| `取不到数据文件所在目录的名字（…）`、`取不到数据文件上 {n} 级目录的名字（…）` | `device_name.source = dir_name`，但取不到那个目录 | 改 `up`，或换一种 `source` <!-- Stop::NameDirMissing --> |
| `器件没有来源文本，也没有可用的命名模板` | 配置校验已拦下，正常走不到 | `paired_grid_name` 要给 `fallback` <!-- Stop::FallbackMissing --> |
| `"{x}" 的第 {n} 个字符不是数字` | `rest_char` 取的位置不是数字 | 改 `index`；编号是多位的改用 `rest_number` <!-- Stop::SiteCharNotDigit --> |
| `"{x}" 不是编号（应为十进制数字）` | 去前缀后剩下的不是纯数字 | 调整 `strip_*`，或改用 `rest_char` <!-- Stop::SiteNotNumber --> |
| `编号 "{x}" 为 0（编号从 1 起）` | 器件编号是 0 | 与用户确认编号规则；从 0 起的编号改用 `order` <!-- Stop::SiteZero --> |
| `块上方与表头行里找不到含 "{k}" 的列` | 表头文字对不上 | 按样例原文改关键字，或改用 `by_index` <!-- Stop::FieldHeaderMissing --> |
| `字段在第 {n} 列，超出网格宽度（{m} 列）` | 列号太大 | 改列号；`along_columns` 时列号是转置后的 <!-- Stop::FieldBeyondGrid --> |
| `光谱容器的配置不完整` | 配置校验已拦下，正常走不到 | 补 `locate` 等 <!-- Stop::SpectraSetupInvalid --> |
| `器件编号重复：编号 {n} 出现了不止一次` | **致命**：不换下一份配置，整个文件不读 | 两个器件块的编号相同。多半是 `site_number` 取错了位，也可能文件真有问题——和用户确认 <!-- Stop::DuplicateSite -->
| `第 {n} 个器件没有编号，按编号落不了位（…）` | **致命**：不换下一份配置，整个文件不读。`device_slots.mapping` 是 `site_minus_1` 时每个器件都要有编号，这个器件没取到 | `performance.site_number` 与 `device_name` 的来源要对得上：名字取常量时，编号不能写 `rest_char` / `rest_number`，改用 `file_rule` / `dir_rule` / `order` <!-- Stop::SiteMissing --> |

### 提示

不算失败，数据照常返回。出现在 CLI 输出的 `warnings`、Python 的 warning、App 的提示里。

| 文案（`{主干}` 是数据文件的文件名主干） | 含义 | 改法 |
| --- | --- | --- |
| `{主干} 光谱文件缺失` | 没找到光谱文件，或器件没有配对的光谱表 | `locate` 的通配与扩展名；文件要在同一目录；`external_file` 的光谱文件要写进 `files.exclude` <!-- Notice::SpectraMissing --> |
| `{主干} 光谱文件缺失`（找到了文件但读不出；默认与缺失同文案） | 读不出 | 光谱文件的编码、分隔符 <!-- Notice::SpectraUnreadable --> |
| `{主干} 光谱文件不匹配` | 结构对不上：波长轴缺失、行 / 列数不等于"器件数 × 每器件点数"、不够波长窗口 | `axis`、`device_split`、`group_size`、`coordinate`、`window` <!-- Notice::SpectraMismatch --> |
| `{主干} 有 {n} 个电压点没有光谱文件：2.6 V、2.8 V …` | 逐点光谱（`external_per_point`）有几个电压点在容差内没有文件，这些点的光谱留 0 | 光谱文件齐全吗；文件名里的电压与数据对得上吗；间距大时用 `align.tolerance` 放宽容差 <!-- Notice::SpectraPointsMissing --> |
| `{主干} 配置槽位数不足，多余数据已跳过（{n} 个器件）` | 器件多于 `device_slots.count`，或编号超出槽位数 | 改 `count`，或用 `"derive_blocks"` <!-- Notice::SlotsOverflow --> |
| `有 {n} 个片子都叫 "{x}"：是不同的片子，没有合并` | 同一次打开里有几个片子同名：片名取自文件名的不合并；或两个上级目录下各有一个同名的器件目录 | 要它们合成一片，让 `chip_name` 取自目录名（或目录名的一段），见"`chip_name`"一节 <!-- Notice::ChipNameDuplicate --> |
| `配置文件 {文件名} 有错，已忽略：{原因}` | 配置目录里有一份配置加载失败（内置配置目录里出错时写的是完整路径），其余照常工作 | `--list-formats` 看原因，改好或删掉那个文件；内置配置目录里的错是安装问题，请用户重新安装 <!-- Notice::ConfigInvalid --> |

光谱的前三种文案可以由配置的 `spectra.check.warnings` 改写，以配置里的为准。

### 配置本身的错误

**校验不过**（`ledata-cli.exe --config <文件>`、装进目录后被忽略、Python 抛 `InvalidConfigError`）：`配置文件 X 不合法：字段路径：原因`。

| 原因开头 | 意思 |
| --- | --- |
| `配置 JSON 无法解析：` | 不是合法的 JSON（多半是多余的逗号、缺引号） |
| `unknown field` | 字段名拼错了，文案里列出认识的字段 |
| `missing field` | 必填项没给 |
| `invalid type: … expected …` | 字段的写法与"配置规范"不符（例如该写 `{ "from": "none" }` 的写成了 `"none"`），照规范里该字段的样子改 |
| 其余 | 字段之间的组合要求，见"组合约束清单" |

**加载失败**（`--list-formats` 的"有错的配置（已忽略）"，此时退出码 1）：

| 原因 | 改法 |
| --- | --- |
| `配置 JSON 无法解析：` | 修 JSON 语法 |
| `配置名 "demo" 与内置配置重名`、`配置名 "demo" 与另一份用户配置重名` | 改 `name`（`demo` 处是你的配置名）；要替换已有的配置就先删掉旧文件 |
| `配置名 "demo" 与另一份内置配置重名` | 内置配置目录里出现了重复的配置：安装不完整，请用户重新安装 LEData |
| `name：配置名不能为空` | 给 `name` |
| `文件不是 UTF-8 编码` | 另存为 UTF-8 |
| `读取失败：` | 文件读不了（被占用、权限） |

### 其他报错

| 报错 | 含义 | 改法 |
| --- | --- | --- |
| `文件名不在任何配置的候选里`（`--debug`） | 文件名不匹配任何配置的 `files.include` | 改通配 |
| `{主干} 表格的格式不受支持` | 试过的配置都停了 | 加 `--debug` 看停点 |
| `没有名为 "…" 的配置，可用的是：…`（`--format`，退出码 2） | 配置名不对 | `--list-formats` 查名字 |
