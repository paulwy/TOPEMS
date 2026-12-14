# 把翻译名当表单值：全站体检（2026-12-08）

## 结论先行

invoice_type 和 SCM 责任人这两处收口之后，用同一把尺子把整个 `apps/web/src` 扫了一遍：`MenuItem value={t(...)}` 这类「下拉框提交翻译文本」的写法还剩 **15 处，集中在 4 个文件**。其中 **7 处真的会写库**（LIMS 样品状态 4 处、LIMS 检验结论 3 处），**4 处是查询参数**（ERP 凭证类型过滤），**3 处是纯展示**（LIMS 评定结果下拉，没有 value/onChange），另有 1 处报表模板类型过滤。

这条不是「展示问题」：中文环境下落库就是「合格 / 待测试」，换成英文环境同一份数据就是 `Pass`，切语言或换账号后历史数据全对不上；查询参数同理会把中文塞进 SQL 条件。

## 存量清单

| 归属 | 用途 | 位置 | 值（zh） |
| --- | --- | --- | --- |
| LIMS | 写库 | `LimsSampleDetailPage.tsx:703/706/709/712` | 待测试 / 测试中 / 已完成 / 已终止 → `updateSample.status` |
| LIMS | 写库 | `LimsTaskDetailPage.tsx:561/564/567` | 合格 / 不合格 / 待定 → `recordForm.conclusion` |
| LIMS | 纯展示 | `LimsSampleDetailPage.tsx:771/774/777` | 合格 / 不合格 / 待定（无 onChange） |
| ERP | 查询参数 | `VoucherFilters.tsx:104/107/110/113` | 收 / 付款 / 调拨 / 记账 |
| 报表 | 查询参数 | `TemplateManagementPage.tsx:856` | 其他 |

## LIMS 的口径冲突（这一步不能靠猜）

同一模块里现在并行着三套状态词：

1. 样品列表表单（`schemas/lims/sample.ts`）的 7 档：待登记 / 待接收 / 已接收 / 待确认 / 已确认 / 检测中 / 已完成，`statusBadge` 的 `colorMap`、`labelMap` 也按中文键硬绑；
2. 样品详情弹窗的 4 档：待测试 / 测试中 / 已完成 / 已终止；
3. 后端条码模块直接写英文码：`sample_barcode.rs` 里 `status = 'received'`、`status = 'destroyed'`。

也就是说「已接收」和 `received` 是同一个意思的两个写法，「待测试」和「检测中」又疑似重复。要收口必须先定一套唯一词表，这属于业务口径，不该由我按字面拍。

建议的唯一词表（7 档，覆盖现有三套）：

`pending_registration` 待登记 / `pending_receipt` 待接收 / `received` 已接收 / `pending_confirm` 待确认 / `confirmed` 已确认 / `testing` 检测中 / `completed` 已完成，终止走 `terminated`（详情页「已终止」映射到这里）。

配套：`qa_lab_samples.status` 生产目前 0 行，加 CHECK 约束零风险；后端在读写两侧做「中文旧值 → 码值」归一（照 `sales_invoice.rs` 的做法），前端 schema 的 options / colorMap / labelMap 改按码值键。

## 已经落地的守卫

`scripts/ci/check-translated-form-values.mjs`：扫描 `MenuItem value={t(...)}` 与 `value={i18n.t(...)}`，和 `scripts/ci/data/translated-form-values-baseline.json` 比对。

- 基线内 15 条带归属、用途、原因，允许存在；
- **新增即失败**（自证：临时插一条不存在 key 的写法 → exit 1 并打印文件与 key；删除后 exit 0）；
- 基线条目在代码里消失后报 stale，也失败——消掉一处就必须删一条，不留虚胖台账。

用法：`node scripts/ci/check-translated-form-values.mjs`。目前没有接进 `check-i18n` 的 7-in-1 主链，原因是 LIMS 词表未定前，把它挂成阻塞项会挡住与它无关的构建；词表落地后建议并入主链。

## 建议次序

1. LIMS 词表定稿（上面 7 档 + terminated），一起改 schema、详情页、后端归一、迁移约束；
2. LIMS 检验结论（合格 / 不合格 / 待定）按同样的方式收口，注意允许空值语义；
3. ERP 凭证类型过滤与报表模板类型：先确认后端期望的参数字典，再决定是改前端下发码值，还是由后端把中文过滤值归一。

## 进展（同日）：LIMS 样品状态已对齐后端

后端 `sample_status.rs` 本来就有唯一词表（received→registered→testing→completed→stored→retrieved→disposed→destroyed），前端自造的「待登记/待接收/待确认/已确认」四态没有落点。按「前端对齐后端」口径收口：

- `packages/shared-types` 新增 `LIMS_SAMPLE_STATUS_CODES` / `LIMS_SAMPLE_STATUS_LABEL_KEY` / `isLimsSampleStatusCode`；
- 样品 schema 的选项、`statusBadge` 的 `colorMap`、`labelMap`、列表过滤参数全部改按码值；
- 样品详情弹窗状态下拉改发码值（received / testing / completed / disposed），文案走词条；
- 迁移 `20261208320000_lims_sample_status_codes.sql` 给 `public.qa_lab_samples.status` 加 CHECK，只允许 8 个码值（生产 0 行，无回填）；
- 基线相应删掉 4 条（`pages.lims_sample_detail_page.k59/k61/k63/k65`），剩 11 条（LIMS 检验结论 3、只读展示 3、ERP 过滤 4、报表过滤 1）。
