LEData Python 接口（随应用分发）
================================

本目录包含 LEData 的 Python 扩展模块（ledata_py.pyd + ledata_py.pyi），
与 LEData GUI 使用同一份 Rust 解析核心，数据口径完全一致。
内置支持 xlsx / xls / xlsm / xlsb / ods 与 txt / tsv（配置在安装目录的 builtin-configs\ 下，只读，
随安装包更新）；其他测试设备的格式写一份配置放进配置目录即可读取（让 Agent 使用随应用分发的
ledata-format-adapt 技能）。

使用方法（Windows，需自备 Python >= 3.10 与 numpy）:

    import sys
    sys.path.insert(0, r"<安装目录>\py-interface")
    import ledata_py

    chip, warning = ledata_py.parse_file(r"D:\data\...,Data,c1.xlsx")
    print(chip.summary())                  # 摘要（面向 Agent，无原始数组）
    print(chip.format)                     # 读出这片子的配置名
    pt = chip.devices[1].spectrum_at(3.5)  # 按电压匹配提取光谱

格式配置:

    ledata_py.config_dir()       # 配置目录
    ledata_py.list_formats()     # {"dir", "builtin_dir", "backup_dir", "formats": [{name, source, extensions, priority}], "problems"}
    ledata_py.parse_file(path, config=r"D:\demo.json")
                                 # config：只用这一份配置文件（适配新格式时实测用），
                                 # 文件不存在或不合法时抛 InvalidConfigError

注意: 必须 sys.path.insert(0, ...)，否则环境里已安装的同名包会被优先加载。
可用 ledata_py.__file__ 验证加载的是否为本目录下的文件。
