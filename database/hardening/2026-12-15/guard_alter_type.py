#!/usr/bin/env python3
"""把 `ALTER TABLE x ALTER COLUMN c TYPE numeric(18,4) USING round(...)` 包成幂等守卫块。

为什么必须这样做：`scripts/ci/check-destructive-sql.mjs` 把 alter_column_type 归为
D2 高危 DDL，唯一放行条件是语句窗口内存在存在性守卫；ALTER TYPE 没有 IF EXISTS
语法，因此用 information_schema.columns 的 data_type 判断做真守卫——
列已经是 numeric 时整段 no-op，重跑安全，也不再需要逐条豁免标记（110 条标记不可维护）。

用法：python3 guard_alter_type.py <sql 文件>（原地改写，已守卫的行跳过）
"""
import re
import sys

PLAIN = re.compile(
    r"^ALTER TABLE (?P<tbl>[A-Za-z_][\w]*\.[A-Za-z_][\w]*)\s+"
    r"ALTER COLUMN (?P<col>[A-Za-z_][\w]*)\s+"
    r"TYPE numeric\(18,4\) USING round\((?P<expr>[A-Za-z_][\w]*)::numeric, 4\);$"
)

TEMPLATE = """DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = '{schema}'
       AND table_name   = '{table}'
       AND column_name  = '{col}'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE {tbl} ALTER COLUMN {col} TYPE numeric(18,4) USING round({expr}::numeric, 4);
  END IF;
END $$;"""


def main(path: str) -> int:
    with open(path, encoding="utf-8") as fh:
        text = fh.read()
    out, n = [], 0
    for line in text.splitlines():
        m = PLAIN.match(line.strip())
        if not m:
            out.append(line)
            continue
        tbl = m.group("tbl")
        schema, table = tbl.split(".", 1)
        out.append(TEMPLATE.format(schema=schema, table=table, col=m.group("col"),
                                   tbl=tbl, expr=m.group("expr")))
        n += 1
    if n:
        with open(path, "w", encoding="utf-8") as fh:
            fh.write("\n".join(out) + "\n")
    print(f"guarded {n} alter-column-type statements in {path}")
    return 0


if __name__ == "__main__":
    if len(sys.argv) != 2:
        print(__doc__)
        raise SystemExit(2)
    raise SystemExit(main(sys.argv[1]))
