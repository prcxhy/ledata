//! 真实样例回归。路径取自 pytest 解析 `.session/fixtures` 下快捷方式后留下的缓存，缓存或目录不可达时跳过。
//!
//! 旧解析器删除后不再有逐字节对拍的基准，这里只核对规模：每个样例目录都能解析，芯片数、提示数、报错数
//! 与已知情况一致（2026-12-09 对拍通过时的结果）。数值是 2026-12 的三份样例，样例换了要相应更新。

mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use ledata_core::parse_dir;

/// 目录名 →（芯片数，带 warning 的条数，报错条数）
const KNOWN: [(&str, (usize, usize, usize)); 3] = [
    ("0", (8, 0, 0)),
    ("20230324 四源&顶发射", (11, 0, 0)),
    // 新格式：3 个成功、1 个光谱不匹配；另有一个故意放进来的无效文件
    ("20260703-新数据", (3, 1, 1)),
];

fn real_sample_dirs() -> Option<Vec<PathBuf>> {
    let cache = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.session/fixtures/resolved.json");
    let text = fs::read_to_string(&cache).ok()?;
    let map: BTreeMap<String, String> = serde_json::from_str(&text).ok()?;
    let dirs: Vec<PathBuf> = map.into_values().filter_map(|target| { let path = PathBuf::from(target); path.is_dir().then_some(path) }).collect();
    (!dirs.is_empty()).then_some(dirs)
}

#[test]
fn real_samples_parse_as_before() {
    // 只用内置配置：不去读开发机上配置目录里的用户配置
    common::isolate_config_dir();
    let Some(dirs) = real_sample_dirs() else {
        eprintln!("真实样例缓存不可用，跳过（先跑一次 crates/ledata-py 的 pytest）");
        return;
    };
    let mut checked = 0;
    for dir in &dirs {
        let name = dir.file_name().and_then(|n| n.to_str()).unwrap_or_default();
        let Some((chips, warnings, errors)) = KNOWN.iter().find(|(known, _)| *known == name).map(|(_, counts)| *counts) else { continue };
        let outcome = parse_dir(dir).unwrap_or_else(|e| panic!("{}：{e}", dir.display()));
        assert_eq!(outcome.chips.len(), chips, "{name}：芯片数变了");
        assert_eq!(outcome.warnings.len(), warnings, "{name}：warning 数变了");
        assert_eq!(outcome.errors.len(), errors, "{name}：error 数变了");
        for chip in &outcome.chips {
            let named = chip.devices.iter().flatten().count();
            assert!(named > 0 && named <= 8, "{name} / {}：有数据的器件数为 {named}", chip.name);
        }
        checked += 1;
    }
    // 一个已知目录都没对上，说明样例换了：提醒维护者更新 KNOWN
    assert!(checked > 0, "缓存里的目录与 KNOWN 对不上：{dirs:?}");
}
