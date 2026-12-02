# PhotoTemplateResourceHub

中文摄影风格开放资源中心（V0.1） · [English](README.en.md)

提供稳定分类 ID、双语标签、来源登记、模板 JSON Schema 与 Rust 查询基础。当前 12 个一级分类、129 个二级分类、206 个标签、8 个候选来源。**实际模板 0 个**，不将索引或示例冒充实物。

- [分类](taxonomy/categories.json) / [标签](taxonomy/tags.json) / [别名](taxonomy/aliases.json)
- [来源](sources/registry.json) / [授权规则](docs/resource-policy.md)
- [路线图](ROADMAP.md) / [架构](docs/architecture.md)

验证：`python -m pip install jsonschema`，`python scripts/validate.py`，`cargo test --workspace`。

第三方资源不得未经文件级许可核查重新分发。原创代码和数据的仓库许可证待维护者确认；第三方许可独立。
