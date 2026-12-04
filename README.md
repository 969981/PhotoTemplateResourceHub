# PhotoTemplateResourceHub

中文摄影风格开放资源中心（V0.37 开发中） · [English](README.en.md)

提供稳定分类 ID、双语标签、来源登记、模板 JSON Schema 与 Rust 查询基础。当前 12 个一级分类、129 个二级分类、206 个标签、8 个候选来源。已登记 1334 个上游候选条目（5 个锁定来源），**实际模板文件 0 个**，不将索引或示例冒充实物。

- [分类](taxonomy/categories.json) / [标签](taxonomy/tags.json) / [别名](taxonomy/aliases.json)
- [来源](sources/registry.json) / [授权规则](docs/resource-policy.md)
- [候选资源统计](indexes/inventory-summary.json) / [接入说明](docs/upstream-ingestion.md)
- [格式验证与真实资源探测](docs/format-validation.md)
- [V0.3 实测基线](indexes/validation-baseline.json) / [V0.4 统一资源目录](docs/catalog-v04.md)
- [V0.4 实测验收](indexes/v04-acceptance.json) / [77项原创授权证据](indexes/openstill-originals-evidence.json) / [真实样片渲染](docs/render-v05.md)
- [V0.5 验收](indexes/v05-acceptance.json) / [摄影模板浏览器与XMP](docs/browser-v06.md)
- [V0.6 验收](indexes/v06-acceptance.json) / [自主中文配方](recipes/chinese-styles.json) / [配方引擎](docs/recipes-v07.md)
- [V0.7 验收](indexes/v07-acceptance.json) / [高级调色配方](docs/recipes-v08.md)
- [V0.8 验收](indexes/v08-acceptance.json) / [Rust 原生引擎](docs/native-v09.md)
- [V0.9 验收](indexes/v09-acceptance.json) / [原生高精度图像](docs/native-image-v010.md)
- [V0.10 验收](indexes/v010-acceptance.json) / [ICC 色彩管理](docs/color-v011.md)
- [V0.11 CI记录](indexes/v011-acceptance.json) / [RAW诊断](docs/raw-v012.md)
- [V0.12 CI记录](indexes/v012-acceptance.json) / [LibRaw 成片处理](docs/raw-v013.md)
- [V0.13 验收](indexes/v013-acceptance.json) / [Windows与RAW配置](docs/windows-v014.md)
- [V0.14 验收](indexes/v014-acceptance.json) / [Tauri 桌面工作台](docs/desktop-v015.md)
- [V0.15 验收](indexes/v015-acceptance.json) / [RAW桌面导入](docs/desktop-v016.md)
- [V0.16 验收记录](indexes/v016-acceptance.json) / [桌面资源库](docs/desktop-v017.md)
- [本地持久化模板库](docs/desktop-v018.md)
- [V0.18 验收](indexes/v018-acceptance.json) / [60款自主风格与真实照片预览](docs/desktop-v019.md)
- [V0.19 验收](indexes/v019-acceptance.json) / [100款风格与编辑迁移](docs/desktop-v020.md)
- [V0.20 验收](indexes/v020-acceptance.json) / [XMP 近似映射](docs/xmp-v021.md)
- [V0.21 验收](indexes/v021-acceptance.json) / [桌面 XMP 导入](docs/desktop-v022.md)
- [V0.22 验收](indexes/v022-acceptance.json) / [XMP 高级色彩映射](docs/desktop-v023.md)
- [V0.23 验收](indexes/v023-acceptance.json) / [XMP V3 曲线与色彩校准](docs/desktop-v024.md)
- [V0.24 验收](indexes/v024-acceptance.json) / [XMP 中文参数编辑器](docs/desktop-v025.md)
- [V0.25 验收](indexes/v025-acceptance.json) / [HSL 与点曲线编辑器](docs/desktop-v026.md)
- [V0.26 验收](indexes/v026-acceptance.json) / [历史 XMP 重新编辑](docs/desktop-v027.md)
- [V0.27 验收](indexes/v027-acceptance.json) / [自主摄影配方创建器](docs/desktop-v028.md)
- [V0.28 验收](indexes/v028-acceptance.json) / [自主配方编辑与导出](docs/desktop-v029.md)
- [V0.29 验收](indexes/v029-acceptance.json) / [历史配方与连续编辑](docs/desktop-v030.md)
- [本地模板管理与备份](docs/desktop-v031.md)
- [备份合并恢复](docs/desktop-v032.md)
- [跨格式数值相似检测](docs/desktop-v033.md)
- [持久化数值指纹索引](docs/desktop-v034.md)
- [本地照片缩略图与多模板对比](docs/desktop-v035.md)
- [模板批量管理及收藏](docs/desktop-v036.md)
- [统一参数适配器](docs/desktop-v037.md)
- [路线图](ROADMAP.md) / [架构](docs/architecture.md)

验证：`python -m pip install jsonschema`，`python scripts/validate.py`，`cargo test --workspace`。

第三方资源不得未经文件级许可核查重新分发。原创代码和数据的仓库许可证待维护者确认；第三方许可独立。
