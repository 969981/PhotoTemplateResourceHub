# Nikon Picture Control 研究 V1

独立参考实现，避免修改 Nikon-Recipes 上游镜像 main。原始样本固定在 [5b5b2d6d](https://github.com/969981/Nikon-Recipes/tree/5b5b2d6d5fc55a5b9b039ebcb1dbaecbad468697)。

## 用法

Python 3.10+，无第三方依赖。
```sh
python scripts/nikon_picture_control.py audit /path/to/Nikon-Recipes out/nikon --expected 282
python scripts/nikon_picture_control.py inspect sample.NP3
python scripts/nikon_picture_control.py edit sample.NP3 edited.NP3 --set contrast=20 --name Edited
python scripts/nikon_picture_control.py xmp sample.NP3 sample.xmp --approximate
python -m unittest discover -s scripts -p test_nikon_picture_control.py
```

## 证据和限制

- 原始记录保留 tag/length/hex/order；严格检查截断和终止符，往返逐字节比较。
- 0310、0020 Flexible Color 参数依据 [开源字段偏移](https://github.com/ssssota/nikon-flexible-color-picture-control/blob/main/src/offset.ts) 与 [解析器](https://github.com/ssssota/nikon-flexible-color-picture-control/blob/main/src/deserialize.ts)，结合真实样本。非 Flexible Color 与 NCP 0100 暂不伪造参数。
- 0x10100 备注、0x0002 曲线；578 字节曲线候选布局：8 字节头、1 字节点数、点坐标、填充、257 个 big-endian uint16；尚未 NX Studio 验证。原始曲线完整保留。
- 曲线启用时五个基本色调字段互斥，不映射特殊码为数值。
- NP3 编辑仅限名称及活跃数值，保留未知记录、第二字节及顺序，不覆盖原始文件。相机实机导入未验证。
- XMP 仅实验性基本色调和 HSL 映射（Cyan→Aqua）；不映射基础相机配置、曲线、锐化或色彩分级。非 Flexible Color 拒绝转换。尚未 Lightroom 导入或色彩标定。
- JSON/CSV/SQLite 生成到本地指定路径；不提交或重新分发第三方原始预设及派生库，许可证待核对。
- 本阶段 Python 参考实现用于验证格式，后续再移植 Rust，暂不变更已有 Rust 工作区。
