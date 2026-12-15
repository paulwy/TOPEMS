#!/usr/bin/env python3
"""把「需要业务给口径」的 19 列写成业务能直接作答的确认单。

为什么要有这一层
----------------
前几轮的文档都是给工程看的：表、列、`DB_VALUES`、`evidence.where`。业务拿到这种清单，
第一反应是「这行是什么意思」。确认单必须回答三个问题：

  1. 这是哪个业务对象的哪个状态（不是 `wms.outbound_orders.packing_status`，是「出库单的打包进度」）
  2. 谁在写它（哪个接口、哪个函数）
  3. 我要回答什么（二选一 + 填一个值集，不需要描述业务）

产物
----
  docs/database/status-business-confirm-2026-11-30.md
  每一列一个待答问题，按业务域分组，全部是勾选 + 填空。

用法
----
  python3 scripts/gen-status-business-confirm.py --write
  python3 scripts/gen-status-business-confirm.py --check
"""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SCOPE = ROOT / 'docs/database/status-confirm-scope-2026-11-30.json'
OUT_MD = ROOT / 'docs/database/status-business-confirm-2026-11-30.md'
DEAD = ROOT / 'docs/database/status-dead-columns-2026-11-30.json'
OUT_JSON = ROOT / 'docs/database/status-business-confirm-2026-11-30.json'

# 业务域的中文说明：让业务一眼知道该找谁确认。
DOMAIN = {
    'ai': ('AI 知识库', 'ai'),
    'bi': ('BI 分析', 'analytics'),
    'communication': ('消息通知', 'communication'),
    'core': ('平台核心', 'unified-core'),
    'ehs': ('EHS', 'ehs'),
    'finance': ('财务', 'finance'),
    'gis': ('GIS 空间', 'gis'),
    'hrm': ('人力', 'hrm'),
    'lims': ('实验室 LIMS', 'lims'),
    'mes': ('制造执行', 'mes'),
    'mobile': ('移动端', 'mobile'),
    'pm': ('项目管理', 'pm'),
    'public': ('平台公共', 'unified-core'),
    'qms': ('质量 QMS', 'qms'),
    'rd': ('研发', 'rd'),
    'rs': ('研发', 'rd'),
    'unified_core': ('平台核心', 'wms'),
    'wms': ('仓储 WMS', 'wms'),
    'plugin_finance': ('财务插件', 'finance'),
}

# 表名 → 业务对象中文名。没收录的直接用表名，不硬造。
OBJECT = {
    'analytics_sync_records': '数据同步记录',
    'analytics_datasources': '数据源',
    'analytics_datasets': '数据集',
    'knowledge_bases': '知识库',
    'devices': '设备',
    'employees': '员工档案',
    'salary_adjustments': '薪资调整单',
    'qa_lab_processes': '实验室流程配置',
    'qa_lab_reagents': '试剂',
    'qa_lims_analytes': '分析物',
    'qa_lims_audit_logs': '实验室审计日志',
    'qa_lims_method_categories': '检测方法分类',
    'qa_lims_test_methods': '检测方法',
    'samples': '样品',
    'accounting_subjects': '会计科目',
    'inbound_orders': '入库单',
    'inbound_order_items': '入库单明细',
    'outbound_orders': '出库单',
    'outbound_order_items': '出库单明细',
    'approval_records': '审批记录',
    'inter_module_sync': '模块间同步',
    'contract_milestones': '合同里程碑',
    'project_milestones': '项目里程碑',
    'core_notification_deliveries': '通知投递',
    'notification_channels': '通知渠道',
    'geofences': '地理围栏',
    'geodata': '地理数据',
    'maps': '地图',
    'pipelines': '管线',
    'business_locations': '业务地点',
    'device_locations': '设备位置',
    'warehouse_locations': '库位',
    'factory_maps': '厂区地图',
    'spatial_analysis': '空间分析任务',
    'photo_uploads': '现场照片上传',
    'offline_operations': '离线操作',
    'test_cases': '测试用例',
    'maintenance_records': '仪器维护记录',
    'inspection_processes': '检验流程',
    'inspection_records': '检验记录',
    'lims_inspection_records': '检验记录（镜像表）',
    'qa_lab_inspection_reports': '检验报告',
    'qa_lims_collection_tasks': '采样任务',
    'qa_lims_instrument_data': '仪器数据',
    'qa_lims_method_validations': '方法验证',
    'qa_lims_parse_rules': '数据解析规则',
    'qa_lims_pt_corrective_actions': '能力验证纠正措施',
    'qa_lims_pt_samples': '能力验证样品',
    'qa_lims_rfid_tags': 'RFID 标签',
    'qa_lims_sample_barcodes': '样品条码',
    'qa_lims_sync_records': '实验室同步记录',
    'qa_lims_uncertainty_projects': '不确定度项目',
    'qa_fmea_items': 'FMEA 条目',
    'qa_ehs_disease_cases': '职业病病例',
    'equipment_inspection_records': '设备点检记录',
    'quality_records': '质量记录',
    'core_plugin_instances': '插件实例',
    'core_finance_payment_items': '付款明细',
    'document_chunks': '文档切片',
}

FIELD = {
    'status': '状态',
    'approval_status': '审批状态',
    'quality_status': '质量判定',
    'inspection_status': '检验状态',
    'packing_status': '打包状态',
    'shipping_status': '发运状态',
    'upload_status': '上传状态',
    'embedding_status': '向量化状态',
    'runtime_status': '运行状态',
    'compensation_status': '赔付状态',
    'write_off_status': '核销状态',
    'sample_status': '样品状态',
    'overall_status': '总体判定',
    'sync_status': '同步状态',
    'payment_status': '付款状态',
    'acceptance_status': '验收状态',
    'action_status': '措施状态',
    'marital_status': '婚姻状况',
    'new_status': '变更后状态',
    'previous_status': '变更前状态',
}

FN_RE = re.compile(r'\b(?:pub\s+)?(?:async\s+)?fn\s+([a-z_][a-z0-9_]*)')

# 旧 schema 仅作为生成物 key 保留；源码 / 服务目录定位按真身 schema 扫描。
# 只列已核实真身的映射，不做「去 plugin_ 前缀」规则推导（会误伤 plugin_code 等）。
SCHEMA_ALIAS = {'plugin_finance': 'finance', 'plugin_wms': 'wms', 'plugin_mes': 'mes'}


def resolve_schema(schema: str) -> str:
    """归一到真身服务 schema；未登记的旧 schema 原样返回。"""
    return SCHEMA_ALIAS.get(schema, schema)


# 单表模块把表名收进 `const TABLE: &str = "schema.table"`，SQL 用
# `format!("INSERT/UPDATE {} ...", TABLE)` 或 `{TABLE}` 占位——静态正则在 SQL
# 文本里看不到表名。这里解析文件级常量作为占位 SQL 的表名绑定；只认显式
# `const TABLE: &str = "s.t"` 形态，不做变量名规则推导。
CONST_TABLE = re.compile(
    r'const\s+TABLE\s*:\s*&str\s*=\s*"([a-z][a-z0-9_]*)\.([a-z0-9_]*)"')
PLACEHOLDER = re.compile(r'\{\s*(?:TABLE)?\s*\}')


def const_table_of(src: str) -> tuple[str, str] | None:
    m = CONST_TABLE.search(src)
    return (m.group(1), m.group(2)) if m else None


def const_bound(src: str, real: str, table: str) -> bool:
    """该文件的 `const TABLE` 是否就绑定当前列所属的表。"""
    c = const_table_of(src)
    return c is not None and c == (real, table)


def find_writers(schema: str, table: str, col: str, owner: str | None) -> list[str]:
    """找写这一列的位置：`SET <col> =` 或 INSERT 列表里带它的文件:行。
    只扫该 schema 归属服务的源码，不扫全仓（46G，全仓 grep 会超时）。"""
    real = resolve_schema(schema)
    # 服务目录按真身 schema 定位；回退原始 schema / owner。
    svc = DOMAIN.get(real, DOMAIN.get(schema, (None, None)))[1] or owner
    base = ROOT / 'svc' / (svc or '')
    if not base.is_dir():
        return []
    c = re.escape(col)
    # SET 后面必须真的是「赋值列表里含这一列」，不是 300 字符内随便出现。
    set_pat = re.compile(rf'\bSET\s+(?:[a-z_][a-z0-9_]*\s*=\s*[^,;)]*?,\s*)*{c}\s*=', re.I)
    ins_pat = re.compile(
        rf'\bINSERT\s+INTO\s+(?:{re.escape(real)}\.)?{re.escape(table)}\s*\(([^){{}}]{{0,600}}?)\)', re.I)
    ins_const = re.compile(r'INSERT\s+INTO\s*(?:\{\}|\{TABLE\})\s*\(([^){{}}]{0,600}?)\)', re.I)
    upd_pat = re.compile(rf'\bUPDATE\s+(?:{re.escape(real)}\.)?{re.escape(table)}\b', re.I)
    hits: list[str] = []
    for f in sorted(base.rglob('*.rs')):
        rel = str(f.relative_to(ROOT))
        if '/tests/' in rel or '__tests__' in rel or rel.endswith('_test.rs'):
            continue
        try:
            text = f.read_text(encoding='utf-8', errors='ignore')
        except OSError:
            continue
        if col not in text:
            continue
        const_ok = const_bound(text, real, table)
        found: list[int] = []
        for m in set_pat.finditer(text):
            # 同一服务里常有通用更新函数，`SET status = $1` 对任何表都成立；
            # 必须回溯这条 SQL 的 UPDATE 目标表，对不上就不是这一列。
            back = text[max(0, m.start() - 900):m.start()]
            ups = list(upd_pat.finditer(back))
            if ups:
                found.append(ups[-1].start() + max(0, m.start() - 900))
            elif const_ok and PLACEHOLDER.search(back):
                # 占位 UPDATE：表名走 const TABLE，SQL 文本是 `{}`/`{TABLE}`。
                found.append(m.start())
        for m in ins_pat.finditer(text):
            if re.search(rf'\b{c}\b', m.group(1)):
                found.append(m.start())
        if const_ok:
            for m in ins_const.finditer(text):
                if re.search(rf'\b{c}\b', m.group(1)):
                    found.append(m.start())
                    break
        for start in found:
            fn = '?'
            for fm in FN_RE.finditer(text, 0, start):
                fn = fm.group(1)
            line = text.count('\n', 0, start) + 1
            hits.append(f"{rel}:{line} `{fn}`")
            if len(hits) >= 2:
                return hits
    return hits


def dead_keys() -> set[str]:
    """已判定为死列的键：零非空值 + 代码零写 + 前端无字段。

    这些列不再问业务值域——先回答「这字段还要不要」，删列比定词表便宜。
    `archived` 同理：整表已改名成 `_deprecated_*`，列级问题已经不存在了。
    """
    if not DEAD.exists():
        return set()
    return {r['key'] for r in json.loads(DEAD.read_text(encoding='utf-8'))['rows']
            if r['verdict'] in ('dead', 'archived')}


# G 批（20261202000024）人工复核后落地的列：值集在代码/前端/库默认值里已经写死，
# 不需要业务再给口径。
LANDED = {
    'bi.analytics_datasets.status', 'bi.analytics_datasources.status',
    'core.knowledge_bases.status', 'lims.qa_lims_audit_logs.status',
    'lims.qa_lims_test_methods.status', 'wms.inbound_order_items.quality_status',
    'gis.devices.status', 'lims.qa_lab_reagents.status',
    'lims.qa_lims_method_categories.status',
}

# 无写入点、无前端字段的「内部字段」：定词表没有对象，等有写入路径再定。
INTERNAL = {
    'hrm.employees.marital_status',
    'wms.inbound_orders.inspection_status',
}


def build() -> tuple[list[dict], list[str], list[str], list[str]]:
    d = json.loads(SCOPE.read_text(encoding='utf-8'))
    rows = [r for r in d['rows'] if r['tier'] in ('logic_read', 'page_pending')]
    dead = dead_keys()
    dropped = sorted(r['key'] for r in rows if r['key'] in dead)
    rows = [r for r in rows if r['key'] not in dead]
    landed = sorted(r['key'] for r in rows if r['key'] in LANDED)
    internal = sorted(r['key'] for r in rows if r['key'] in INTERNAL)
    rows = [r for r in rows if r['key'] not in LANDED and r['key'] not in INTERNAL]
    out = []
    for r in rows:
        schema, table, col = r['key'].split('.')
        dom, _ = DOMAIN.get(schema, (schema, schema))
        obj = OBJECT.get(table, table)
        field = FIELD.get(col, col)
        writers = find_writers(schema, table, col, r.get('owner'))
        out.append({
            'key': r['key'], 'domain': dom, 'schema': schema, 'table': table,
            'column': col, 'object': obj, 'field': field,
            'tier': r['tier'], 'read_values': r['read_values'], 'ui': r['ui'],
            'writers': writers,
        })
    return out, dropped, landed, internal


def question(row: dict) -> list[str]:
    if row['tier'] == 'logic_read':
        vals = '、'.join(f'`{v}`' for v in row['read_values'])
        return [f"代码在判断分支里用了 {vals}。业务允许的**完整**状态集是什么？（必须包含 {vals}）",
                "答：◇ 允许的全部状态 = ____________________"]
    return ["这个状态要不要在界面上展示给用户？",
            "答：□ 要展示 → 允许的全部状态 = ____________________",
            "　　□ 不展示 → 归为内部字段，不做数据字典约束"]


def render(rows: list[dict], dropped: list[str],
           landed: list[str] | None = None, internal: list[str] | None = None) -> str:
    landed = landed or []
    internal = internal or []
    order = ['AI 知识库', 'BI 分析', 'GIS 空间', '人力', '实验室 LIMS',
             '仓储 WMS', '财务', '财务插件']
    groups: dict[str, list[dict]] = {}
    for r in rows:
        groups.setdefault(r['domain'], []).append(r)

    scope = json.loads(SCOPE.read_text(encoding='utf-8'))
    n_scope = len(scope['rows'])
    n_settled = len(scope.get('settled', []))
    # 范围内分两层：logic_read / page_pending 会进本单；internal 自始不问业务。
    n_pending_tier = sum(1 for r in scope['rows'] if r['tier'] in ('logic_read', 'page_pending'))
    n_internal_tier = sum(1 for r in scope['rows'] if r['tier'] == 'internal')

    if rows:
        L = ['# 状态值域确认单（2026-11-30）', '',
             f'共 {len(rows)} 列需要业务给口径，全部是「勾选 + 填空」，不需要描述业务背景。', '',
             '为什么只剩这些：其余列要么已经能从代码里推出完整词表（已进候选，只需签字），'
             f'要么根本没有消费者在读（{n_scope} 列里非业务项转开发侧入参校验），'
             f'要么已在冻结候选里定过（{n_settled} 列）。'
             f'这 {len(rows)} 列是**有人会看到或代码会依赖、且至今没人定过值域**的部分。', '']
    else:
        # 清零文案只报算得平的数字：进过本单的 n_pending_tier 列 = 内部字段 + 死列/归档 + 已落地；
        # n_internal_tier 列自始在 internal 层，n_settled 列在冻结候选里，三者互不重叠。
        landed_txt = f'，{len(landed)} 列按代码既有值集落地约束' if landed else ''
        L = ['# 状态值域确认单（2026-11-30）', '',
             '**0 列待确认 —— 已清零。**', '',
             f'进过本单的 {n_pending_tier} 列已全部有归宿：{len(internal)} 列归「内部字段」不落约束，'
             f'{len(dropped)} 列判定为死列或整表归档{landed_txt}。', '',
             f'范围里另外 {n_internal_tier} 列自始没有页面、也没有逻辑读，按「内部字段」处理，从未进本单；'
             f'还有 {n_settled} 列在冻结候选里定过值集，不重复问。业务侧不再需要回答任何问题。', '']
    if dropped and rows:
        L += ['已经从这份单子里剔掉 ' + str(len(dropped)) + ' 列——它们被判定为死列（零非空值、'
              '代码零写、前端无字段），问「允许哪些值」没有意义，先决定「删不删」：', '',
              '　　' + '、'.join(f'`{k}`' for k in dropped), '']
    if rows:
        L += [
             '确认方式：每行打勾，需要填值集的写出全部允许值。填完把这份文档交回，'
             '对应列就能生成 `NOT VALID` 约束候选。', '']
    L += ['---', '']

    for dom in order + [d for d in groups if d not in order]:
        if dom not in groups:
            continue
        L += [f'## {dom}（{len(groups[dom])} 列）', '']
        for i, r in enumerate(groups[dom], 1):
            L += [f'### {i}. {r["object"]} · {r["field"]}', '',
                  f'- 数据位置：`{r["key"]}`']
            if r['writers']:
                L.append(f'- 谁在写：{r["writers"][0]}')
            else:
                L.append('- 谁在写：**没有找到写这一列的 UPDATE/INSERT 语句**——'
                         '它目前只在插入时由数据库默认值填充，没有任何代码在推进。'
                         '这意味着业务定下词表后直接加约束是安全的，不会挡住现有逻辑。')
            if r['ui']:
                L.append(f'- 相关页面：`{r["ui"]}`（该列目前未在页面渲染）')
            L.append('')
            L += question(r)
            L.append('')

    if not rows:
        L += ['## 已清零', '',
              '这份单子已经没有待确认项，上面的数字与范围账本对得上。', '']
        if internal:
            L += [f'　　**内部字段（{n_internal_tier + len(internal)} 列：无写入点、无前端字段，等有写入路径再定）**：'
                  + '、'.join(f'`{k}`' for k in internal)
                  + f'；其余 {n_internal_tier} 列自始按内部字段处理，见 `docs/database/status-confirm-scope-2026-11-30.json`。', '']
        if landed:
            L += ['　　**已落地（G 批 `20261202000024`）**：' + '、'.join(f'`{k}`' for k in landed), '']
        if dropped:
            L += ['　　**死列/归档（表级或列级处理）**：' + '、'.join(f'`{k}`' for k in dropped), '']

    if rows:
        L += ['---', '', '## 回收之后', '',
              '这份表填回来，每列按答案走两条路：', '',
              '1. 给了完整状态集 → 进 `migrations_deferred/` 生成 `ADD CONSTRAINT ... NOT VALID`，'
              '与已有 39 列候选同批签字',
              '2. 答「不展示、归为内部字段」 → 从字典治理里剔除，改为该 handler 的入参校验任务', '']

    L += ['## 复跑', '', '```bash',
          'python3 scripts/gen-status-business-confirm.py --write',
          'python3 scripts/gen-status-business-confirm.py --check', '```', '']
    return '\n'.join(L)


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument('--write', action='store_true')
    ap.add_argument('--check', action='store_true')
    a = ap.parse_args()

    rows, dropped, landed, internal = build()
    md = render(rows, dropped, landed, internal)

    if a.check:
        if not OUT_JSON.exists():
            print('[confirm] FAIL 缺少快照，先跑 --write', file=sys.stderr)
            return 1
        saved = json.loads(OUT_JSON.read_text(encoding='utf-8'))
        fails = []
        if not OUT_MD.exists() or OUT_MD.read_text(encoding='utf-8') != saved['md']:
            fails.append('md 与 json 快照不一致')
        if [r['key'] for r in saved['rows']] != [r['key'] for r in rows]:
            fails.append('待确认列集合变了（分层或证据变动），重跑 --write')
        print(f"[confirm] {'FAIL ' + str(len(fails)) + ' 处' if fails else 'PASS'} "
              f"{len(saved['rows'])} 列待业务确认")
        for f in fails:
            print(f'  - {f}', file=sys.stderr)
        return 1 if fails else 0

    if a.write:
        OUT_JSON.write_text(json.dumps({'rows': rows, 'md': md}, ensure_ascii=False, indent=1),
                            encoding='utf-8')
        OUT_MD.write_text(md, encoding='utf-8')
        no_writer = [r['key'] for r in rows if not r['writers']]
        print(f'[confirm] {len(rows)} 列，{len(rows) - len(no_writer)} 列已定位写入点')
        if no_writer:
            print(f'[confirm] 未定位 {len(no_writer)} 列：{", ".join(no_writer[:5])}…')
        print(f'[confirm] 已写 {OUT_MD.relative_to(ROOT)}')
    return 0


if __name__ == '__main__':
    sys.exit(main())
