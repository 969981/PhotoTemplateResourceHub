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

## V1.2 经典模式与曲线证据

- 0100 固定记录与 0310 非 Flexible Color 分别进入候选语义路径；原始值、特殊码与类型字节均保留，不将候选参数用于 XMP 或编辑。
- 经典字段依据 [NCP community specification](https://monochrome.sutic.nu/2026/08/14/nikon-custom-picture-controls-recipes.html) 与 [classic tagged parser](https://github.com/tvgenious89/nikon-pc/blob/main/assets/js/core.js)。基础枚举未识别时保留数值，不猜测名称。
- 曲线布局有 257×uint16 (offset 64) 与 256×uint16 (offset 66) 两种社区解释；见 [Horshack](https://github.com/horshack-dpreview/NikonPictureControlsDev) 与 NCP community specification。新增全量 15-bit 范围、首字、点数及 X 坐标顺序统计，不把范围检查视为渲染证明。曲线编辑仍禁用。

## V1.3 曲线拟合与颜色编辑

- 比较 257 项、跳过首项的 256 项、跳过末项的 256 项，各用线性和自然三次样条；报告 MAE/RMSE/MAX。未建模 gamma/levels/尼康渲染，不代表恢复原版算法。
- 支持 edit --color blender.red.hue=17 --color grading.shadows.hue=245；保留高位标志与非目标记录。真实样本验证三个代表字段。
- 支持 edit --comment "new text"，仅限已有 NUL 填充备注，固定长度，不修改标志；新增/扩容未支持。

## V1.4 曲线候选与批量 XMP

- 增加 24 种 257 项自然样条候选：采样坐标、Gamma（候选十进制编码）、levels 与两种量化。保留原有六种作为基线。候选仅用于误差研究，不修改原始 LUT。
- XMP 增加三段色轮（SplitToning Shadow/Highlight Hue/Saturation、ColorGrade Midtone、各区 Lum）、混合和平衡，使用原始控制点生成 ToneCurvePV2012。参考 https://github.com/muukii/LightroomPresetControl/blob/main/Example.xmp 。负色度截断，曲线 gamma/levels 未折入，均不保证视觉一致。
- audit 生成 xmp/*.xmp 及 xmp-manifest.json；UUID 按源路径+SHA 确定性产生；经典 18 个预设跳过，记录原因。只对 XML 结构与参数映射验收，未实际导入 Lightroom；CI 仍仅上传汇总审计，避免未授权派生资源分发。

## V1.5 XMP 反向读取与模板回写

- from-xmp INPUT.xmp TEMPLATE.NP3 OUTPUT.NP3 --strict --report report.json：反向映射基础色调、HSL、分级共最多 41 个数值字段。要求原始 Flexible Color 模板，不从空白创建 NP3；未支持 Adobe 参数逐项记录，严格模式拒绝任何未映射或互斥参数。原始未知字节保留。
- xmp --approximate --bake-curve：将已有 257 项原始 LUT 采样为 16 个 Adobe 曲线控制点，间接保留原始 levels/Gamma 的影响；不是 Adobe 渲染一致性保证。默认仍用原控制点。改变或新增曲线的反向写入明确拒绝，直到 LUT 生成验证通过。
- 批量审计增加原始 XMP 回写无变化、baked 曲线回写无变化、修改红色色相回写三类测试；不分发第三方衍生资源。

## V1.6 字段变异与实验曲线编辑

- audit 对每个 Flexible Color 预设的 41 项候选 XMP 字段独立变异，核对应用报告、实际字节变化白名单及独立读回；互斥/无效字段计入 inapplicable，不算通过。
- edit-curve INPUT.NP3 OUTPUT.NP3 --points points.json --experimental：仅已有 Flexible Color 曲线且点数不变，使用 V1.4 最佳候选算法重新生成 257 项 LUT。原始曲线头、填充、其他 Tag 完整保留。未修改曲线字节一致。尚未确认原版生成算法或实机导入，不自动将修改的 XMP 曲线写入。
- curve-residuals.json 保存每样本 MAE、最大误差、精确采样数；审计汇总记录全量统计。CI 不发布原始或派生预设。

## V1.7 JSON 无损恢复与曲线容量研究

- from-json INPUT.json OUTPUT.NP3 [--source-path "目录/文件.NP3"]：按有序原始 Tag 还原，严格验证长度、SHA-256、已知语义与原始记录一致性。单条 inspect JSON 与 recipes.json 列表均支持；仅做无损恢复，语义修改需显式 edit/from-xmp，禁止静默忽略。
- edit-curve --experimental --resize：仅已有曲线、2..20 点，原模板未使用点槽须全为 00 或 FF；仅变更计数、20 点槽、LUT，保持未知 49..63 字节。未证实填充方式的模板拒绝 resize，不自动新增或删除曲线 Tag。
- 154 条 LUT 按 gamma、输入输出范围、端点、非单调控制点等重叠特征分类，比较常量/线性/三次端点外推和三种量化。保留 V1.6 默认算法，不根据同一样本的最小误差自动选择算法。CI 只公开聚合审计。

## V1.8 Gamma/Levels 作用域与重复样本审计

- 固定自然样条、257 项、15-bit 量化，比较 Gamma 指数（正/倒数/忽略）、7 种执行顺序、输入输出范围各两种处理，共 84 种候选。保持 V1.7 默认写入算法不变。
- 对完整 578 字节曲线块 SHA-256 去重，分别统计原始样本、唯一曲线块、未精确重建样本、唯一未精确样本；输出排名和完全一致曲线/采样数。每曲线最佳候选仅为研究诊断，不作为生产算法。
- 另核对 noobsaibot666/nikon_cps_generator-converter 的 src/np3_tonecurve.py：其外部样本存在不同的点表解释，不直接应用于当前 154 条 X 坐标递增样本；需独立外部语料验证，不静默改变现有布局。

## V1.9 外部语料交叉验证

- 固定 [noobsaibot666/nikon_cps_generator-converter@5200e9d](https://github.com/noobsaibot666/nikon_cps_generator-converter/tree/5200e9d693891491afdac84c367bbd046fb2f3bd/docs/samples) 的 17 个样本，单独执行 audit-external，不复制源文件到本仓库。源文件及来源许可保留在上游。
- 对同一曲线块同时读取 0x09 与 0x0B 两种点表解释，比较严格递增、首尾点、偏移后的序列关系；比较 257 项原始 LUT 与默认候选的实际误差。已人工核对 5 个外部曲线：0x0B 相当于跳过第一个控制点，并读入后续填充，不能据此推断另一种格式。0x42 跳过首个 LUT word；该外部样本首字均为零，但本库大量非零首字，不能全局舍弃。
- 外部审计独立验证 JSON/容器重建、UTF-8 备注读取与原长写回，记录实际样本的最大点数和备注长度。无相机或 Lightroom 实机验证。V1.8 最优研究候选 MAE 42.342539（Gamma 位于输出映射后），完整精确仍 112/154，默认写入算法不变。

## V2.0 曲线模式转换与 XMP 实验回写

- 外部固定样本 vanilla/tonecurve-noop、comment-a/comment-a-tonecurve 逐 Tag 比较：仅名称、五项基础色调（0x1900..0x1d00，80 01→01 01）及末尾 578-byte Tag 2 存在差异。新增曲线使用已观测默认 header 与 257 项候选 LUT；保留原备注、其他 Tag。原状态不符合观测模式则拒绝。
- add-curve INPUT OUTPUT --points points.json --experimental；remove-curve INPUT OUTPUT --restore scalar-values.json --experimental（必须显式提供 contrast/highlights/shadows/whites/blacks，不能凭空恢复已被曲线覆盖的数值）。
- from-xmp ... --experimental-curve 支持新增曲线及默认 levels 模板上的已有曲线修改，2..20 点；非默认 levels 暂拒绝以避免重复变换，互斥基础色调不静默写入。默认仍拒绝修改曲线。
- 全量验证新增/移除的字节保护、恢复原标量后的往返及代表性 XMP 曲线导入。仍是实验格式，不等于 NX Studio/相机实际导入。

## V2.1 经典模式保守转换与跨语言 Schema

- 经典 18 个样本单独统计 base code、格式、字段状态；已知代码沿用公开 community enum，未知代码不根据配方名称猜测。参考 https://github.com/tvgenious89/nikon-pc 与 Nikon Picture Control Utility 2 帮助。
- classic-xmp INPUT OUTPUT --approximate：独立部分转换，只映射有效 -3..3 经典对比度/饱和度（线性比例假设）、已知 Monochrome 灰度标志、原始 LUT 16 点采样。无任何映射时拒绝输出；不假造 CameraProfile，不承诺视觉一致，不纳入原有 264 个 Flexible Color 验收。全量部分转换生成 classic-manifest.json 与 xmp-classic-partial/，CI 仍只上传聚合审计。
- schemas/nikon-recipe-v1.schema.json 定义结构化记录，CI 使用 Draft 2020-12 校验全部目录；二进制 digest 与长度由 restore_json 核验，不由 Schema 代替。schemas/nikon-fields-zh.json 提供中文参数字典，供后续 Rust/Tauri 使用。

## V2.2 Rust 原生容器与跨语言读回

- 新增 workspace crate nikon-core（serde/serde_json），独立实现 big-endian TLV、严格终止符检查、原序列化、未知/重复 raw Tag 保留、语义 Tag 重复拒绝。
- nikon-inspect inspect INPUT 输出 JSON；roundtrip INPUT OUTPUT 只创建新文件，禁止覆盖。Flexible Color 基础参数、状态、HSL、分级、备注、曲线控制点/Levels/257 项 LUT 独立解码。经典模式仅识别容器、版本和名称，不宣称移植经典语义；曲线生成、编辑、XMP 尚留在 Python。
- scripts/check_nikon_rust_parity.py 对两份固定语料逐文件比对原始字节和已移植语义字段（不含 Python 拟合诊断、SHA-256、经典字段）。新增独立 CI job，避免将旧 Python 验收冒充 Rust 验收。

## V2.3 Rust 原生参数写入与经典读取

- 移植经典 NP3/NCP 字段和状态候选解析，保持 Python 的未知 base code 与原始值语义。Rust 编辑请求使用 JSON，支持名称、9 项基础参数、24 项 HSL、11 项色彩分级以及已有固定长度 UTF-8 备注；不支持经典模式写入和曲线生成。所有编辑在克隆容器上完成，错误不修改输入，CLI 只创建新文件。
- nikon-inspect edit INPUT REQUEST.json OUTPUT。请求示例 {"name":"Portrait","parameters":{"saturation":-10},"colors":{"blender.red.hue":5},"comment":null}。
- 全量 parity 对两个语料库独立比较全部适用字段的单字段变异与组合编辑输出，包含经典候选语义，不将不适用项算为成功。

## V2.4 Rust 原生曲线引擎

- 新增 curve.rs，独立移植 Python 的默认自然三次样条、Gamma/Levels 顺序、257 项采样与 ties-to-even 量化。predict-lut INPUT 输出候选 LUT（不是原版算法完全恢复）。
- nikon-inspect curve INPUT REQUEST.json OUTPUT --experimental：operation=edit（points、resize）、add（points）、remove（restore 五项显式数值）。保持模板保留位与互斥标志，拒绝未验证的 padding / Tag 顺序及非法状态。原曲线无修改时原样保留，不重新生成。
- 两份语料对照候选 LUT 全部采样值、固定点编辑、2/20 点 resize、曲线增删的完整输出字节。不适用样本单列。未进行相机/NX Studio 实测，仍属实验功能。

## V2.5 Rust JSON 无损恢复及 XMP 导出

- 新增 json_recipe.rs：SHA-256、完整有序记录、长度校验、语义一致性（含曲线）；支持单条与路径选择目录。inspect 输出兼容参考 JSON 的摘要及曲线布局字段，不包含昂贵的拟合诊断。from-json INPUT OUTPUT [SOURCE_PATH] 只新建文件。
- 新增 xmp.rs：Flexible Color 的 41 项候选映射、原始控制点或 16 点 baked LUT、确定性 UUID、XML 转义；CLI xmp INPUT OUTPUT --approximate [--bake-curve]。不假造 CameraProfile；经典部分导出及 Rust XMP 反向解析留待后续。
- 两语料验证 Rust JSON→Rust、Python JSON→Rust、Rust JSON→Python 恢复字节；XMP 比较映射和曲线并由 Python 严格无操作回写。仍不等于 Adobe/Nikon 渲染一致。

## V2.6 Rust XMP 双向原生转换

- roxmltree 解析 RDF Description 属性/子节点、ToneCurvePV2012；拒绝 DTD/ENTITY、超大 XML、冲突属性与非法曲线。from-xmp INPUT TEMPLATE OUTPUT --strict|--relaxed [--experimental-curve]，输出 JSON 报告。模板无修改则完整字节保留；严格模式拒绝未映射/不适用参数。曲线写入仅显式实验开关、默认 Levels 或无曲线模板，2..20 点。
- classic-xmp INPUT OUTPUT --approximate 移植经典部分导出（仅候选对比度/饱和度、单色灰度、16 点 LUT），不声称视觉一致或支持经典回写。
- CI 比较两套语料普通/baked XMP 无操作回写，逐项 XMP 数值变异、适用曲线修改和经典部分导出的 Python/Rust 映射与完整字节。

## V2.7 Tauri 桌面接入（首版）

- 原摄影工作台新增 Nikon 预设编辑器独立 dialog；原图、LUT、自主配方功能不改。通过原生文件对话框读取 NP3/NCP（含无扩展名），2 MB 上限；经典只读、Flexible Color 基础/HSL/分级、名称、已有备注可编辑，曲线互斥参数禁用。原始 Tag JSON 可查看。
- 后端 NikonState/Draft 独立保存原始与当前容器，以 SHA-256 token 校验草稿版本；应用、恢复、另存、JSON、近似 XMP 导出；只创建新文件，失败清理，不修改源文件。未应用修改阻止导出。曲线暂为只读，图像渲染不在此版本范围。
- Windows 构建增加前端语法检查及 Nikon 文档；新增后端会话测试。实际 GUI 点击与相机导入尚待实测。

## V2.8 桌面色调曲线与 XMP 导入

- 增加真实原始/当前 LUT 与 Rust 候选 LUT 绘图、控制点显示、数值编辑、2–20 点增减、添加和删除。原版曲线算法仍有 42 条未精确恢复；曲线预览非照片效果。候选计算不修改草稿，实验应用需确认；删除需提供五项显式恢复值。已有满 20 点模板无法验证填充时仍拒绝缩减。
- XMP 原生文件选择、严格/宽松检查、可选实验曲线，检查与应用分离；报告列出跳过项和 SHA-256。后端检查不修改草稿，应用重新校验 token。前端未应用数值或曲线阻止导出/转换，原文件不覆盖。
- 新增桌面会话测试；三段色轮图形控件留待下一轮（现有数值编辑保持）。Windows 实际 GUI 点击、相机及 Adobe 渲染仍待实测。

## V2.9 本地 Nikon 摄影预设库

- 新建本地 nikon-presets.sqlite，保存原始 BLOB、SHA-256、名称/文件名、格式、语义模式、收藏标志；内容去重保留首次导入名称。原始第三方资源不随程序分发。通过多选文件或递归目录导入（每批 500；跳过 symlink 和 .git；识别无扩展名 NCP 魔数）。
- 名称/文件名检索，格式/模式及收藏过滤，100 条分页，跨页最多选择 500 项；编辑库内副本而非修改库记录。两份预设对比语义字段和原始曲线，不把差异数当作视觉距离。
- 批量导出选中库记录的近似 XMP，以完整 SHA-256 命名、拒绝覆盖，逐项报告失败；经典标记 partial。未保存草稿不参与批处理。暂不提供自定义风格标签、删除、库内编辑版本保存和色轮图形控件。
- Windows CI 新增固定 282 文件资源库导入/去重/分页/批量转换/拒绝覆盖测试；只上传程序与说明，不上传第三方配方。

## V3.0 本地分类、派生版本和撤销重做

- 在现有 SQLite 库上以独立 metadata/derivations 表增量迁移；中文自由分类、最多 12 个自定义标签、名称/分类/标签统一检索。分类建议只是可选词表，不按文件名猜测风格。
- 当前已应用草稿可按 SHA-256 保存独立版本，原记录及其标签不覆盖；记录源预设 SHA-256，多来源可追踪（源文件不一定已经导入库）。事务内完成新增与派生关系。
- 32 步内存撤销历史，覆盖数值、曲线、XMP 应用及恢复；无修改不入栈，新编辑清空重做。预览和 XMP 检查不入栈；重启不保留草稿历史。界面禁止未应用参数直接导出、版本保存或撤销。
- 增加 SQLite 分类/派生与草稿历史单测；照片渲染与图形色轮尚未接入。Windows 最新验收仍以 CI 真实结果为准。

## V3.1 Nikon 照片近似预览与 CUBE

- 复用已有 Nikon XMP 导出及 xmp-display-approx-v3 渲染算法，生成33³显示 RGB LUT。优先使用原始 LUT 的16点采样；不假造相机 Profile/RAW 解码、锐化或 Adobe 等价性。经典模式部分转换，灰度等未映射项由报告明确列出。
- 当前草稿和最多4个库内预设可对主工作台已导入照片进行同源近似对比，0–100%强度，原照片只读，返回原图/预览/映射与损失报告。单项失败独立展示；不缓存缩略图，不在此版输出全尺寸照片。
- 导出独立33阶 CUBE 采用满强度映射，禁止覆盖。照片预览强度不改变导出的 LUT；前端要求确认。新增 LUT/合成照片单测（待CI）。图形色轮尚未接入。

## V3.2 图形化颜色编辑与原尺寸导出

- 三段色轮支持点击/拖动和方向键，色相与正色度双向同步数值框；负色度仅用数值或滑块，加载时不改写原值。八通道 HSL 彩色滑块同步整数数值，显示渐变仅为界面参考，不代表 Nikon 的色彩响应。所有操作仍走草稿应用与原生范围验证。
- 复用原尺寸、ICC 与 16 位 PNG 导出管线，按当前预览强度处理照片；只创建新文件，不覆盖输入。尚未验证 Nikon 相机/Adobe 渲染等价性。
- 新增 Node 色轮坐标测试及固定282文件 LUT 全量测试：264 Flexible Color 必须生成有效33³ LUT，18经典部分映射或明确无可映射全局字段；不把未映射算作成功。不上传预设或生成的LUT。缩略图缓存与相似度检索后续实现。

## V3.3 编译修复与相似预设检索

- 修复 Windows CI E0308：文件扩展名 String 转为 &str。V2.9/V3.0 原运行失败不重标为成功。
- 新增近似显示RGB特征：17阶LUT、125个均匀RGB探针、17个灰阶探针，共426维；同语义模式内按RMS距离排序，不宣称感知相似度/原版渲染。最多500候选、返回12项，失败单列，按内容SHA-256与算法版本缓存。
- 本地合成144×96色卡缩略图，固定色块/灰阶、33阶近似LUT、每批最多12项，SQLite缓存最多500条；不使用用户照片生成缓存。无第三方预设再分发。
- CUBE 导出可选17/33/65阶，原照片预览保持33阶。新增相似度、缓存回归测试，等待实际CI。图形色轮前一版仍待Windows验收。

## V3.7 全库风格分析

- 以 V3.6 全量通过的 Windows 构建 a7876cf 为基线。复用426维特征缓存，最多500项；按语义模式生成对称RMS距离矩阵，跨模式为null，不推断视觉等价。按SHA稳定排序进行贪心完全链接分组（非最优层次聚类），组内任意两项均不超过阈值，默认0.03是启发式，可调0–0.20。组代表为组内距离和最小的真实预设。零距离不是二进制相等；近似对统计不删除任何资源。
- 未分类条目仅在阈值内最近5个有人工分类的同模式近邻中，至少2个支持且严格多数时提出建议；无标注/冲突则不推荐。不会写入分类或猜测风格标签。
- 桌面显示分组、成员、代表及分类建议，支持选择组内记录、另存完整JSON矩阵，拒绝覆盖；显示失败记录。新增282文件矩阵对称性、模式隔离、分组阈值、重复缓存与确定性专项测试。CI不上传第三方预设或矩阵。

## V3.8 实际风格图谱

- V3.7 实测282个有效向量、34813个同模式距离、4808个跨模式空值、12个零距离对、22个阈值0.03近似对、264个分组、282个重复缓存命中。基线Windows构建成功。
- 新增基于真实矩阵的分组排序Canvas热力图（全部或指定模式，灰色null，可调色阶上限），点击单元读取真实RMS及选择对应配方，键盘可通过两个下拉框选择；不会生成虚构矩阵。
- 双锚点二维距离投影：每个语义模式选择真实距离最远的一对预设，横/纵坐标分别为到A/B的原矩阵距离。确定性SHA次序，重合点可能存在；不宣称PCA、MDS或二维保距。点选及下拉框选择配方。
- 每个风格组支持分页生成合成RGB色卡，每批12个，复用现有缓存。导入、版本保存、分类修改或阈值更改会清除旧分析。新增纯JS几何/矩阵排序测试。实际Windows图形交互仍需验收。

## V3.9 零距离配方消歧

V3.8 Windows 已通过全部CI（22个Rust桌面测试、5个JS测试、282个全量向量）。
- 对同模式426维特征的零距离组合做只读审计，逐Tag比较记录数量、长度、等长单记录变更字节偏移及顺序；另列原有语义字段差异。
- 对比映射后的基础/高级渲染输入、完整17和33阶CUBE，统计不同采样点数、通道最大误差及RMS。分别标记探针采样碰撞、未表示语义差异、渲染模型碰撞、元数据或未解析二进制差异。类别是证据分类，不是尼康相机等价结论。
- 本地UI可选择配方对并另存JSON；最多审计200对，拒绝覆盖。全量CI要求固定282源文件的12对全部审计并输出逐对名称、字段、Tag和LUT差异计数，不发布原始预设或完整LUT。新增合成名称/锐化差异测试。PCA、多阈值分析和直接渲染后续推进。

## V4.0 实验混合渲染：原始257点主曲线

原有XMP渲染及相似度缓存保持不变。新增显式可选 stored_curve 模式：读取实际257个15位原始LUT样本，在现有主曲线阶段进行线性插值，替换16点8位XMP曲线；不二次应用曲线头部gamma/levels。其他基础/HSL/分级仍使用原XMP近似映射，应用阶段和显示RGB假设未获相机证实，输出3D网格仍有采样误差。无曲线文件严格返回旧LUT，报告注明回退。支持照片预览/对比、CUBE及PNG导出，默认仍旧算法。全量测试154曲线、128无曲线，逐点节点测试及新旧17阶RGB RMS对照；不声称更接近真实相机。旧风格索引与碰撞审计不改算法身份。
## V4.1 直接色彩参数实验模式

新增独立 nikon-direct-display-v1：Flexible Color 从原始语义JSON读取6个全局色调参数、8通道HSL、三段色彩分级与257点曲线，不经XMP序列化/解析。沿用既有显示RGB经验系数，负色度使用有符号色偏（不是已证明的 Nikon 负色度定义）。分级亮度、混合、平衡直接读取，异常数值跳过并报告。经典18项明确回退至原始曲线混合模式。原有XMP和stored_curve模式及缓存保持不变。新增正负色度、HSL响应测试及264+18全量对照，输出负色度文件/区域、跳过值和相对混合模式变化数量。尚未验证相机色彩等价，锐化等空间参数仍不应用。
## V4.2 实验空间细节处理

V3.9 实测12对零距离：9对仅名称Tag，3对存在清晰度/经典滤镜差异，完整17/33阶LUT均一致。新增 direct_spatial 模式，在直接色彩（经典回退）后进行三尺度亮度局部对比：归一化短边半径约1/4/16像素每1000像素，边缘扩展的可分离滑动均值，经验增益0.12/0.10/0.08，支持正负参数。原生RGB/RGBA8/16位保留，非透明alpha才可执行，零强度精确无操作，最多6000万像素。预览/PNG均接入；CUBE仍只含全局色彩并明确报告空间效果未应用，经典滤镜未实现。新增合成边缘、平场、alpha、强度测试及282文件空间参数/图像回归；尚未验证原厂相机算法或实机效果。旧模式与相似度缓存不改。
## V4.3 经典单色滤镜与碰撞复验

V4.0 实测154/154曲线LUT变化、128/128无曲线一致，最大17阶RGB RMS=0.00540310。实际文件证据 Onipan HC 0C00=8100，+R=8300；Premium Dreamy Mono=8400，Peep=8300。ExifTool Nikon PictureControl FilterEffect/ToningEffect枚举（https://exiftool.sourceforge.net/TagNames/Nikon.html）与 Nikon Z8 官方说明（https://onlinemanual.nikonimglib.com/z8/en/picture_controls_37.html）交叉支持候选名称；不证明独立NP3全部枚举或相机系数。
新增 direct_full opt-in 模式：经典已知Monochrome或有效滤镜候选枚举使用实验RGB加权灰度，再应用现有曲线/基础映射及可选色调，最后图像空间处理。滤镜权重为自定；未知码值不推断名称，非单色候选保留direct_color。调色类型0x80–0x89候选，非B&W仅在数值强度1–7时应用，强度尺度未经实机验证。Deep Tone原厂内置滤镜未复现。旧四模式不变。专项CI逐个审计18经典预设、并在合成彩色边缘图像上验证三组已知碰撞是否分离，不代表真实相机验证。
## V4.4 实验特征 V2

V4.1 实测264/264直接色彩、18/18回退、248个相较混合模式变化、0个负色度区域/越界值；V4.2 实测282/282空间处理、274非中性。V2保留426全局RGB探针（direct_full 17阶全局色彩），附加48个固定512×384三频率灰度条纹图的实际空间响应采样，独立于全局色彩，非原始滑杆数值。距离为sqrt(0.8*RGB块均方差+0.2*空间块均方差)，权重及阈值未经感知标定。原V1缓存、相似度检索、零距离审计保留；全库分析和JSON导出可切换版本，缓存按算法键隔离。新增合成清晰度响应及282样本新旧矩阵、零距离、分组、缓存复用测试；实际结果待CI，不声称相机等价。
## V4.5 新旧索引迁移审计

V4.3 实测18经典全量回归、13项单色候选、0项调色强度应用、3/3原始碰撞在合成图像分离；V4.4 实测282/282向量、34804距离变化、3个旧零距语义碰撞分离、9个仅名称差异保留、无新增零距、27近似对、259组。经典未知base 0x080f的Kodachrome仅因滤镜字段被归为单色候选，此解释需独立证据确认，不视为已恢复原厂基底。
V4.5 对同一完整资源库快照比较组成员交叠、拆分/合并、组内关系变动、近似对阈值跨越、距离平均绝对/有符号差、最大30个距离变化。固定10档加当前阈值扫描统计近似对数量（不是重新聚类）；只读分析，不迁移写入人工标签。UI显示汇总、阈值表和可选择配方对，JSON保留完整交叠与关系变更。合成分区测试及原282项V2 CI内追加迁移专项。
## V4.6 44项参数响应与经典基础码证据

V4.5 实测迁移248组成员不变、2旧组拆分、7新组合并；0.03阈值20对保留、7新增、2移除；平均绝对变化0.0170814107，平均有符号变化-0.0164570994。新增合成参数响应测试：6全局、24 HSL、11分级、3空间控制，单参数两侧扰动经现有Container编辑API生成实际二进制；分级使用明确非零色度上下文，使Hue/Blending/Balance可观测；RGB统计17阶14739通道样本，空间统计48个V2探针，分别报告RMS、最大差和变化值数量。不是相机测量，也不跨单位排名。经典18项只读证据清单记录base/原始filter/toning/strength及状态，不从滤镜推断基础模式名称。未知base保留null；0x080f仍需独立证据。V2及旧渲染不改。桌面新增两个只读审计入口，CI增加44项合成响应与18项经典证据全量验证。
## V4.7 双参数交互响应

新增14组预设的2×2因子试验（11组RGB、3组空间，56次渲染），使用既有二进制编辑API逐角构造，计算混合有限差分 f(H,H)-f(H,L)-f(L,H)+f(L,L)，输出RMS、最大残差、绝对残差大于0.0001的数量及条件单参数响应。非零可能源于截断、量化和非线性，不能解释为相机内真实交互；不对RGB/空间跨单位排名。不覆盖全部44项组合，未引入跨空间/全局混合试验。桌面新增交互入口与响应/经典证据表，保留完整JSON显示。经典码值名称、渲染行为、缓存均保持原样，等待独立原厂证据。新增CI专项测试，实际数值待验收。
## V4.8 九级全范围参数扫描

V4.6 Windows全量通过：44项双向响应、18经典证据、10未知基础、8未知且有效滤镜候选。新增44项每项九个覆盖已知端点的测试值（396次扰动渲染，另有3个基准向量）。不是逐个合法步长穷举；色相0–360循环、混合0–100、锐化-3–9、中等锐化/清晰度-5–5，其余有符号-100–100。每点记录相对基准RMS、相邻RMS及单位步长变化、端点向量弦线残差；统计零变化区间、RGB输出边界占用（非内部截断证明），空间探针不统计RGB边界。UI新增选参曲线及逐点表，保留完整JSON。CI独立显式执行九级专项并输出44项统计，旧渲染和缓存不改；未取得真实相机参考值。
## V4.9 原厂参考数据与误差测量

新增 nikon_reference 模块、示例清单与采集规程。输入/参考/NP3 文件SHA-256绑定，要求实际尺寸、ICC策略、对齐确认、设备/软件/采集记录及ROI。以当前选定模式33阶全尺寸100%渲染，复用统一像素管线。输出逐区域RGB RMSE/MAE、最大误差、带符号均值、色块均值Lab D65 Delta E76；明示不是Delta E00/相机等价证明。支持本地文件对话框及拒绝覆盖JSON输出。合成同源闭环、已知像素差、Lab端点、错误哈希和ROI守卫测试；未提供真实Z8/NX Studio文件，实际相机误差尚不可测。旧特征算法和缓存不变。
## V5.0 CIEDE2000 与五引擎参考对照

新增标准CIEDE2000公式（kL=kC=kH=1）及10个公开文献参考Lab对、对称和恒等测试。仍基于编码sRGB色块均值转换Lab D65，非逐像素平均或D50。单报告v2增ΔE00统计和等区域权重RGB RMSE。批量模式一次加载/验证同一清单，依次五引擎渲染并保存独立ROI报告、相对XMP变化、完整时的最低均值ΔE00并列项；部分失败不排名。合成闭环加入5模式测试，未得到真实相机数据，未拟合系数。
## V5.1 可配置系数与留出集拟合

V4.9 Windows参考测量41/41测试通过。新增4个全局色彩系数（contrast/saturation/HSL hue/grading chroma），默认值维持既有计算，配置校验与有限边界。独立拟合入口：1–4训练及1–4留出参考清单，每组2百万像素预算，拒绝重复清单/数据集ID及跨组图像SHA重叠，Flexible Color限定。两轮有界坐标搜索最多17次训练目标评价；留出仅在搜索后比较默认与候选。等数据集等区域平均色块ΔE00，记录候选hash/来源/完整轨迹；不自动应用、不改旧索引、不拟合空间/RAW/基础配置。合成搜索与默认兼容单元测试待CI；无真实相机数据，不能报告相机拟合结果。
## V5.2 合成像素反求闭环

V5.0与V5.1 Windows已通过，44/44桌面测试（含9专项）。新增无外部图片的确定性已知系数反求：4种单因素预设，训练/留出两种独立生成RGB采样网格，各64色块，真实16位像素渲染并沿用Delta E00目标与有界搜索。测试要求训练和留出误差均下降，四个系数归一化范围误差不超过0.1250001（搜索步长量级）。报告已知目标/候选、搜索轨迹、误差；不自动应用。真实相机标定仍缺数据。新增桌面按钮及CI单元测试，结果待验收。
## V5.3 混合反求与候选配置对照

新增四组混合参数预设（四个系数同时激活，含正负参数），训练/留出各64色块×4，沿用同一目标与有限搜索。要求训练及留出下降，记录四系数残差，不要求精确恢复。候选配置可从V5.1拟合报告或独立nikon-calibration-config-v1导入，严格校验renderer、系数范围和typed JSON SHA-256；来源报告hash仅记录，不是签名。针对指定同一参考数据比较默认/候选，支持另存JSON，不启用、不修改现有缓存。CI显式输出两组反求实际数值；新增配置篡改、越界与默认闭环测试。待CI，真实相机标定仍缺参考。
## V5.4 离网格细化搜索与局部可辨识性

V5.3实测独立及混合两组均16次评价恢复四目标（浮点舍入量级），训练/留出平均ΔE00均为0；这是同模型合成闭环，目标位于可达网格。新增离网格四系数目标0.00693/0.00731/0.367/0.00263，保留粗搜、追加4轮步长减半的坐标细化，总训练评价上限49；留出不参与搜索。另8次训练有限差分计算768通道局部Jacobian，输出RMS/Gram/相关性/双重正交化局部数值秩。CI验收目标训练细化误差下降、留出下降、秩4、四系数范围归一化误差<5%；结果待CI。当前仅合成入口，不替换实际用户拟合器、不启用候选。
## V5.5 量化与噪声鲁棒性

V5.4全量验收：离网格粗搜0.555578，细化训练2.479981→0.030459，留出2.486286→0.030094，48次训练评价、局部秩4/4，最大范围归一化系数残差0.479167%。新增三组参考图像扰动：8位舍入、逐像素逐通道均匀整数噪声±2、逐色块逐通道偏差±3（编码sRGB 8位级别，固定LCG种子、训练/留出不同），保留未扰动留出目标；每组训练最多49次，额外8次局部辨识性评价。输出扰动与干净留出误差、系数误差、秩、完整轨迹；CI要求训练和两类留出误差降低、最大归一化系数残差<15%。合成实验待验收，不是传感器模型或真实相机标定，不启用候选。
## V5.6 13系数扩展与Huber目标

独立ExtendedCoefficients结构保留V1四项及digest，新增阴影/高光/黑白色阶/HSL色度及亮度/分级亮度、平衡、混合宽度9项；所有13项有限范围保持现有默认计算。新增26次17阶端点响应审计及独立三轮13维坐标搜索（最多79次训练评价），训练目标可选平均ΔE00或k=1缩放Huber，训练/留出均报告原始平均ΔE00以统一比较；候选hash/来源/轨迹保存，不自动启用。新增默认兼容/界限/目标函数/端点测试，待CI。V2配置导入及完整图像反求尚未实现，无真实相机标定。