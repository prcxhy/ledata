"""ledata_py 的配置目录接口：config_dir / list_formats / config= 参数 / InvalidConfigError / chip.format。

conftest 的自动 fixture 已把 LEDATA_CONFIG_DIR 指到一个空目录（只有内置配置）；
需要用户配置的用例用 monkeypatch 把它改到自己的目录。
"""
import json
import os

import openpyxl
import pytest

import ledata_py as lp

BUILTINS = ["xpqy-columnbands", "xpqy-rowblocks", "text-tsv"]

# 一份用户配置：每器件一块（空行分隔）、按列号取字段、名字去掉前缀 "D" 后是编号、4 个槽位。
# 器件名模板与内置配置不同，结果一眼能分清是哪份配置读的
DEMO = {
    "name": "demo",
    "files": {"include": ["*.xlsx"]},
    "reader": {"kind": "spreadsheet"},
    "match": {"header_text": "EQE"},
    "chip_name": {"source": "file_stem"},
    "performance": {
        "layout": {"type": "row_bands", "separator": {"type": "blank_line"}},
        "header": {"offset": 0, "size": 1},
        "fields": {"locator": "by_index", "u": 1, "j": 3, "luminance": 5, "eqe": 6},
        "device_name": {"source": "block_first_cell", "strip_prefix": "D", "template": "T{text}@{chip}"},
        "site_number": {"from": "rest_number"},
    },
    "device_slots": {"count": 4, "mapping": "site_minus_1", "tags": "letters"},
}


def use_config_dir(monkeypatch, tmp_path):
    """把配置目录指到 tmp_path 下的 configs（已创建）并返回它"""
    configs = tmp_path / "configs"
    configs.mkdir()
    monkeypatch.setenv("LEDATA_CONFIG_DIR", str(configs))
    return configs


def write_demo_sample(parent, stem, devices):
    """DEMO 配置能读的表：表头 + 器件块（块之间空一行），每块 2 个电压点"""
    parent.mkdir(exist_ok=True)
    wb = openpyxl.Workbook()
    ws = wb.active
    ws.append(["Device", "V", "I", "J", "P", "L", "EQE"])
    for index, name in enumerate(devices):
        if index > 0:
            ws.append([])
        for i in range(2):
            ws.append([name, i, 0.0, 0.1, 0.0, 10.0, 5.0])
    path = parent / f"{stem}.xlsx"
    wb.save(path)
    return path


def names_of(chip):
    return [d.name for d in chip.devices if d is not None]


def test_config_dir_and_list_formats(tmp_path, monkeypatch):
    # conftest 已指到一个空目录：只有内置配置，没有问题
    assert lp.config_dir() == os.environ["LEDATA_CONFIG_DIR"]
    report = lp.list_formats()
    assert set(report) == {"dir", "formats", "problems"}
    assert report["dir"] == lp.config_dir()
    assert report["problems"] == []
    assert [f["name"] for f in report["formats"]] == BUILTINS
    assert report["formats"][0] == {
        "name": "xpqy-columnbands", "source": "内置", "extensions": ["xlsx", "xls", "xlsm", "xlsb", "ods"], "priority": 0,
    }

    # 装了一份用户配置和一份坏配置：用户配置排在内置之后、source 是文件路径；坏配置记在 problems 里
    configs = use_config_dir(monkeypatch, tmp_path)
    (configs / "demo.json").write_text(json.dumps(DEMO), encoding="utf-8")
    (configs / "broken.json").write_text("{ 这不是 JSON", encoding="utf-8")
    report = lp.list_formats()
    assert report["dir"] == str(configs)
    assert [f["name"] for f in report["formats"]] == [*BUILTINS, "demo"]
    assert report["formats"][-1] == {
        "name": "demo", "source": str(configs / "demo.json"), "extensions": ["xlsx"], "priority": 0,
    }
    assert len(report["problems"]) == 1
    assert report["problems"][0].startswith("配置文件 broken.json 有错，已忽略：配置 JSON 无法解析")


def test_user_config_is_used_by_default_and_chip_names_the_format(tmp_path, monkeypatch):
    configs = use_config_dir(monkeypatch, tmp_path)
    (configs / "demo.json").write_text(json.dumps(DEMO), encoding="utf-8")
    # 配置目录里有坏配置不影响解析，问题只在 list_formats 里
    (configs / "broken.json").write_text("{ 这不是 JSON", encoding="utf-8")
    data = tmp_path / "data"
    write_demo_sample(data, "a", ["D1"])
    path = write_demo_sample(data, "sample", ["D1", "D2"])

    chip, warning = lp.parse_file(str(path))
    assert chip.format == "demo"
    assert warning is None
    assert len(chip.devices) == 4
    assert names_of(chip) == ["T1@sample", "T2@sample"]

    result = lp.parse_dir(str(data))
    assert [c.format for c in result.chips] == ["demo", "demo"]
    assert names_of(result.chips[1]) == ["T1@sample", "T2@sample"]
    assert lp.list_formats()["problems"]


def test_config_argument_uses_one_config_file(tmp_path):
    # 这份配置文件没装进配置目录：默认读不了
    file = tmp_path / "demo.json"
    file.write_text(json.dumps(DEMO), encoding="utf-8")
    path = write_demo_sample(tmp_path / "data", "sample", ["D1"])

    with pytest.raises(lp.UnsupportedFormatError):
        lp.parse_file(str(path))

    chip, warning = lp.parse_file(str(path), config=str(file))
    assert chip.format == "demo"
    assert warning is None
    assert names_of(chip) == ["T1@sample"]

    result = lp.parse_dir(str(path.parent), config=str(file))
    assert [c.format for c in result.chips] == ["demo"]

    # 只用一份读不了这份文件的配置 → 不支持
    other = tmp_path / "other.json"
    other.write_text(json.dumps({**DEMO, "name": "text-only", "files": {"include": ["*.txt"]}}), encoding="utf-8")
    with pytest.raises(lp.UnsupportedFormatError):
        lp.parse_file(str(path), config=str(other))

    # 不合法 / 不存在 → InvalidConfigError
    bad = tmp_path / "bad.json"
    bad.write_text("{ 这不是 JSON", encoding="utf-8")
    with pytest.raises(lp.InvalidConfigError, match="配置文件 .* 不合法"):
        lp.parse_file(str(path), config=str(bad))
    with pytest.raises(lp.InvalidConfigError, match="配置文件 .* 不合法"):
        lp.parse_dir(str(path.parent), config=str(bad))
    invalid = tmp_path / "invalid.json"
    invalid.write_text(json.dumps({**DEMO, "nope": 1}), encoding="utf-8")
    with pytest.raises(lp.InvalidConfigError, match="不合法"):
        lp.parse_file(str(path), config=str(invalid))
    with pytest.raises(lp.InvalidConfigError, match="配置文件不存在"):
        lp.parse_file(str(path), config=str(tmp_path / "missing.json"))
