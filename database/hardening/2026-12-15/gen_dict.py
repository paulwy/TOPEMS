#!/usr/bin/env python3
"""把生产导出的字典参考种子清洗成唯一权威种子。

输入：database/baseline/dict_reference_seed.sql（78 类 / 397 项，含冒烟测试行与软删行）
输出：database/seeds/default_dict_data.sql（平台租户 0000 的全量激活字典，按 code 键幂等 UPSERT）

清洗规则（决定，不再讨论）：
  1. deleted_at 非空的行走（软删即废弃）；
  2. code 以 TST_ 开头、category=test 的行走（冒烟测试残留）；
  3. name 为空的行走（无法展示）；
  4. 输出按 (tenant_id, code) / (dict_type_id, code) UPSERT，与库里的部分唯一索引
     `ux_core_dict_types_*_active` / `ux_core_dict_items_*_active` 对齐——
     这两个索引带 `WHERE deleted_at IS NULL` 谓词，冲突目标必须带上同样的谓词，
     否则 PostgreSQL 报 'no unique or exclusion constraint matching the ON CONFLICT specification'。
"""
import re
import sys
from pathlib import Path

# 仓库相对：CI / Linux 上也能直接重跑（原来写死 macOS 绝对路径，跑一次就 FileNotFoundError）
REPO = Path(__file__).resolve().parents[3]
SRC = REPO / "database/baseline/dict_reference_seed.sql"
DST = REPO / "database/seeds/default_dict_data.sql"
PLATFORM = "00000000-0000-0000-0000-000000000000"


def split_tuple(s: str):
    """切分 SQL 括号内的单行 VALUES 元组（支持 '' 转义）。"""
    out, cur, q = [], [], False
    i = 0
    while i < len(s):
        c = s[i]
        if q:
            if c == "'":
                if i + 1 < len(s) and s[i + 1] == "'":
                    cur.append("''")
                    i += 2
                    continue
                q = False
            cur.append(c)
        elif c == "'":
            q = True
            cur.append(c)
        elif c == ",":
            out.append("".join(cur).strip())
            cur = []
        else:
            cur.append(c)
        i += 1
    if "".join(cur).strip():
        out.append("".join(cur).strip())
    return out


def parse(path):
    types, items = [], []
    pat = re.compile(
        r"^INSERT INTO public\.(core_dict_types|core_dict_items) \(([^)]+)\) VALUES \((.*)\) ON CONFLICT",
        re.M,
    )
    for m in pat.finditer(open(path, encoding="utf-8").read()):
        table, cols, vals = m.group(1), m.group(2), m.group(3)
        colnames = [c.strip() for c in cols.split(",")]
        values = split_tuple(vals)
        row = dict(zip(colnames, values))
        (types if table == "core_dict_types" else items).append(row)
    return types, items


def keep(row):
    if row.get("deleted_at", "NULL").upper() != "NULL":
        return False
    code = row["code"].strip("'")
    if code.startswith("TST_"):
        return False
    if row.get("category", "''").strip("'") == "test":
        return False
    if row.get("name", "NULL").upper() == "NULL" or row["name"] == "''":
        return False
    return True


TYPE_COLS = ["code", "name", "name_en", "category", "description", "status"]
ITEM_COLS = ["code", "name", "name_en", "value", "sort_order", "status"]

TYPE_SET = ("DO UPDATE SET name = EXCLUDED.name, name_en = EXCLUDED.name_en, "
            "category = EXCLUDED.category, description = EXCLUDED.description, "
            "status = EXCLUDED.status, deleted_at = NULL, updated_at = NOW();")
ITEM_SET = ("DO UPDATE SET name = EXCLUDED.name, name_en = EXCLUDED.name_en, "
            "value = EXCLUDED.value, sort_order = EXCLUDED.sort_order, "
            "status = EXCLUDED.status, deleted_at = NULL, updated_at = NOW();")


def emit_types(rows):
    """类型：不写死 UUID，冲突键 (tenant_id, code)，命中即刷新内容。"""
    lines = []
    for r in rows:
        vals = ", ".join(r.get(c, "NULL") for c in TYPE_COLS)
        lines.append(
            "INSERT INTO public.core_dict_types "
            "(id, code, name, name_en, category, description, status, tenant_id) "
            f"VALUES (gen_random_uuid(), {vals}, '{PLATFORM}') "
            "ON CONFLICT (tenant_id, code) WHERE deleted_at IS NULL " + TYPE_SET
        )
    return "\n".join(lines)


def emit_items(rows, code_by_id):
    """条目：父类型按 code 现查（不依赖固定 dict_type_id），冲突键 (dict_type_id, code)。"""
    lines = []
    for r in rows:
        type_code = code_by_id.get(r["dict_type_id"].strip("'"))
        if type_code is None:
            continue
        vals = ", ".join(r.get(c, "NULL") for c in ITEM_COLS)
        lines.append(
            "INSERT INTO public.core_dict_items "
            "(id, dict_type_id, code, name, name_en, value, sort_order, status, tenant_id) "
            f"SELECT gen_random_uuid(), t.id, {vals}, '{PLATFORM}' "
            "FROM public.core_dict_types t "
            f"WHERE t.tenant_id = '{PLATFORM}' AND t.code = '{type_code}' "
            "ON CONFLICT (dict_type_id, code) WHERE deleted_at IS NULL " + ITEM_SET
        )
    return "\n".join(lines)


def main():
    types, items = parse(str(SRC))
    types = [r for r in types if keep(r)]
    codes = {r["code"].strip("'") for r in types}
    items = [r for r in items if keep(r)]
    # 只保留仍存在的类型的项
    type_ids = {r["id"].strip("'"): r["code"].strip("'") for r in types}
    code_by_id = type_ids
    items = [r for r in items if r["dict_type_id"].strip("'") in type_ids]

    header = f"""-- ============================================================================
-- database/seeds/default_dict_data.sql
--
-- **唯一权威字典种子**。内容由 database/baseline/dict_reference_seed.sql 清洗生成
-- （脚本：database/hardening/2026-12-15/gen_dict.py，勿手改本文件）。
--
-- 口径：
--   · 平台字典挂在租户 {PLATFORM}，作为模板；
--   · 租户字典由 public.fn_seed_tenant_dicts(tenant_id) 从模板复制，不在应用层拼 SQL；
--   · 幂等：类型按 ON CONFLICT (tenant_id, code) WHERE deleted_at IS NULL、
--     条目按 ON CONFLICT (dict_type_id, code) WHERE deleted_at IS NULL UPSERT（唯一索引是部分索引，必须带谓词），
--     内容可刷新、不产生重复，且不依赖固定 UUID（兼容历史上由不同来源创建的同 code 字典）；
--   · 已剔除：软删行、TST_ 冒烟行、category=test、name 为空的行。
--
-- 体量：{len(types)} 类 / {len(items)} 项。
-- 用法：psql -v ON_ERROR_STOP=1 -f database/seeds/default_dict_data.sql
-- ============================================================================

BEGIN;

SELECT set_config('app.tenant_id', '{PLATFORM}', true);
SELECT set_config('app.rls_system', 'on', true);

{emit_types(types)}

{emit_items(items, code_by_id)}

DO $$
DECLARE t INTEGER; i INTEGER;
BEGIN
  SELECT count(*) INTO t FROM public.core_dict_types WHERE tenant_id = '{PLATFORM}' AND deleted_at IS NULL;
  SELECT count(*) INTO i FROM public.core_dict_items ii
    JOIN public.core_dict_types tt ON tt.id = ii.dict_type_id
   WHERE tt.tenant_id = '{PLATFORM}' AND ii.deleted_at IS NULL;
  IF t < {len(types)} THEN RAISE EXCEPTION '字典类型不足：期望 {len(types)}，实际 %', t; END IF;
  IF i < {len(items)} THEN RAISE EXCEPTION '字典项不足：期望 {len(items)}，实际 %', i; END IF;
  RAISE NOTICE '字典种子校验通过：% 类 / % 项', t, i;
END $$;

COMMIT;
"""
    open(DST, "w", encoding="utf-8").write(header)
    print(f"types={len(types)} items={len(items)} -> {DST}")


if __name__ == "__main__":
    sys.exit(main())
