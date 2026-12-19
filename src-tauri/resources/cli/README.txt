LEData 命令行接口（随应用分发）
================================

本目录包含 ledata-cli.exe，与 LEData GUI 使用同一份 Rust 解析核心。
内置支持 xlsx / xls / xlsm / xlsb / ods 与 txt / tsv（配置在安装目录的 builtin-configs\ 下，只读，
随安装包更新）；其他测试设备的格式写一份配置放进配置目录即可读取（让 Agent 使用随应用分发的
ledata-format-adapt 技能）。

常用命令:

    ledata-cli.exe <数据文件或目录>                    # 摘要 JSON（面向 Agent）
    ledata-cli.exe <...> --voltage 3.5                # 摘要附加各器件 3.5V 处光谱段
    ledata-cli.exe <...> --voltage 3.5 --site 1A      # 仅指定器件
    ledata-cli.exe <...> --full                       # 全量数据（体积大）
    ledata-cli.exe <...> --csv performance            # GUI 同口径 TSV（Origin 可直贴）
    ledata-cli.exe <...> --csv spectra --voltage 3.5  # GUI 同口径光谱 TSV

格式配置:

    ledata-cli.exe --list-formats                     # 内置配置目录、配置目录、可用的配置、有错的配置
    ledata-cli.exe --config-dir                       # 配置目录
    ledata-cli.exe <...> --format <配置名>             # 只用这一份已安装的配置
    ledata-cli.exe <...> --config <配置文件.json>      # 只用这一份配置文件（适配新格式时实测）
    ledata-cli.exe --config <配置文件.json>           # 不带路径：只校验这份配置
    ledata-cli.exe <...> --debug                      # stderr：读不出来时每份配置停在哪一步

输出 JSON 里 formats 与 chips 平行，是各片子实际用的配置名。

退出码: 0 成功 / 1 数据类失败（--list-formats 发现有错的配置、或找不到内置配置目录时也是 1）/ 2 用法错误
