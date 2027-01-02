#!/usr/bin/env python3
"""权限码三端对账（BE 强制点 ↔ FE 声明 ↔ DB core_permissions）。

背景
----
权限码在本仓有三个落点：
  1) DB   public.core_permissions.code        —— 运行时权威（RBAC 判定读它；
          生产库实测 public 1636 行 / iam 0 行，代码里 40 处只读 public.*，
          治理迁移 20261027200000_core_schema_duplicates_cleanup.sql 也明文定义 public 为权威。
          `iam` 侧的同名表是早期归位尝试留下的副本：脚本按「空副本 vs 有数据」裁决，
          两份都非空且行数不同时判红，要求先用 --db-schema 指认权威）
  2) BE   svc/lib 里的权限门，共四种形态，必须都收：
          a) 直呼字面量        require_permission("wms:read", …)
          b) 包装函数间接传码  fn guarded(_, code, _) { …require_permission(code)… }
                               guarded(&s, "bi:dashboard:read", Router::new())
          c) 枚举形式          check_permission(&claims, &ModulePermission::EquipmentWrite)
                               （码由 shared/permission.rs 的 to_shared() 映射推出）
          d) 模块级门          require_module_access("bi") / require_module_write("bi")
                               只吃模块名、不成码：「该模块内任一权限/任一写码」，
                               决定细码在运行时是否生效，单列 module_gates 记账
  3) FE   apps/web/src/config/permissions.ts 的 generated 块（由迁移生成）
          + public.core_menus.permissions->>'permission'（菜单可见性依赖它）

已有工具只覆盖其中两段：
  - scripts/ci/gen-permissions.mjs       迁移 ↔ FE 常量（--check 已接入 lefthook）
  - scripts/ci/check-menu-permission-codes.mjs  菜单权限 ⊆ DB（需 DSN）

**缺的是 BE 这一段**。BE 里写了一个库里没有的码，后果不是"报错"而是静默失效：
非超管用户永远 403（superuser 走短路所以开发和联调时看不出来）；反过来库里有的码
BE 从不校验，则是"配了权限但拦不住"。这两类都只能靠集合比对发现。

用法
----
  python3 scripts/audit_permission_consistency.py                 # 离线（DB 取 FE 生成块口径）
  python3 scripts/audit_permission_consistency.py --verify-db --dsn "dbname=topems_prod"
  python3 scripts/audit_permission_consistency.py --gate           # 门禁（有 BE 缺失即 exit 1）
  python3 scripts/audit_permission_consistency.py --json
  python3 scripts/audit_permission_consistency.py --dsn <dsn> --db-schema iam   # 手工指定权威 schema

退出码：0 通过 / 1 门禁失败 / 2 要求连库但连不上
"""
from __future__ import annotations

import argparse
import json
import os
import re
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

# A4（2026-11-30）：OpenAPI 注解的"已知文档漂移"基线。
# 注解里的权限码是**文档声明**，不参与鉴权（鉴权只认 require_permission/check_permission），
# 但写错会误导联调。462 条历史漂移里绝大多数是"库里只有粗码、注解用了细粒度资源名"，
# 机械替换会造出语义错误的合法码，所以登记基线、只挡新增，而不是假装修好。
ANNOTATION_BASELINE = os.path.join(ROOT, 'scripts', 'ci', 'openapi-annotation-baseline.json')
MIGRATIONS_DIR = os.path.join(ROOT, 'database', 'migrations')

FE_PERMISSIONS_TS = os.path.join(ROOT, 'apps', 'web', 'src', 'config', 'permissions.ts')

# BE 的权限强制入口。新增入口时把函数名加进来，否则会漏检。
BE_CALLS = (
    'require_permission',
    'require_any_permission',
    'require_all_permissions',
    # 按 HTTP 方法分流的读写门（GET/HEAD/OPTIONS 走 read_code，其余走 write_code）。
    # 两个码都是精确码，实参是字面量：不收它就等于把 automation / rate-limit /
    # business-tools 整片路由组当成「只被 auth_middleware 保护」。
    'require_permission_rw',
    'check_permission',
    'check_permission_with_scope',
    'check_permission_superuser',
    'has_permission',
)

CODE_RE = re.compile(r'^[a-z][a-z0-9_\-]*(?::[a-z0-9_\-]+)+$')
LITERAL_RE = re.compile(r'"([a-z][a-z0-9_:\-]{2,})"')
MODULE_NAME_RE = re.compile(r'"([a-z][a-z0-9_\-]{0,30})"')

# 模块级门（形态 d）：只吃模块名，不产出权限码。语义见
# lib/shared-auth/src/middleware/permission.rs：require_module_access = 「持有该模块内
# 任一权限」，require_module_write = 「模块内任一写码（GET/HEAD 放行）」。它们不是某个
# 具体码的强制点，但决定了细码在运行时是否真的生效，所以必须单独记账——既不能当成码，
# 也不能丢（丢掉会得出「该模块后端完全没门」的错误结论）。
MODULE_GATE_CALLS = ('require_module_access', 'require_module_write')

# 包装函数间接传码（形态 b）：按子域分组挂门时，字面量不落在 require_permission 的实参上，
# 而在这层 helper 的调用点上。只扫直呼会把 bi / tms / aps 整片判成「后端从不校验」——
# 366 个菜单码实测有 161 个后端有门，而直呼口径只认得出 30 个。
FN_HEAD_RE = re.compile(r'\bfn\s+(\w+)\s*\(')
RAW_STR_RE = re.compile(r'(?:br|rb|r)(#*)?"')
TEST_FN_RE = re.compile(r'#\[(?:tokio::)?test\b[^\]]*\]')

SKIP_DIRS = {'target', 'node_modules', '.git', 'dist', 'build', '.next'}


def _iter_files(base: str, exts: tuple[str, ...]):
    for dirpath, dirnames, filenames in os.walk(os.path.join(ROOT, base)):
        dirnames[:] = [d for d in dirnames if d not in SKIP_DIRS]
        for name in filenames:
            if name.endswith(exts):
                yield os.path.join(dirpath, name)


def _call_bodies(text: str, func: str):
    """返回某个调用的括号内文本（按括号配平截取，支持多行）。

    返回值不含最外层的 `)`：形态 b 要按位置取实参，多一个 `)` 会把裸标识符
    变成 `code)`、让 `str.isidentifier()` 判假，整批包装调用就静默漏掉了。
    """
    for m in re.finditer(re.escape(func) + r'\s*\(', text):
        # 跳过函数定义（`pub fn require_permission(`）
        head = text[max(0, m.start() - 8):m.start()]
        if re.search(r'\bfn\s+$', head):
            continue
        i = m.end()
        depth, j = 1, i
        while j < len(text) and depth > 0:
            ch = text[j]
            if ch == '(':
                depth += 1
            elif ch == ')':
                depth -= 1
            j += 1
        yield text[i:max(i, j - 1)]


CFG_TEST_RE = re.compile(r'#\[cfg\(test\)\]')
SECURITY_ATTR_RE = re.compile(r'security\(\(\s*"BearerAuth"\s*=\s*\[([^\]]*)\]')


def _strip_test_modules(text: str) -> str:
    """砍掉文件里的 #[cfg(test)] 段（Rust 惯例放在文件末尾）。

    不这么做，测试里造权限的字符串会被当成生产强制点——实测 13 条"缺失"里
    有 9 条是测试夹具（data:read、tenant:manage、iam:users_read …）。
    """
    m = CFG_TEST_RE.search(text)
    return text[:m.start()] if m else text


def _mask_source(src: str) -> tuple[str, str]:
    """返回 (去注释·保留字符串, 去注释·去字符串)，两者与原文等长。

    遮注释：`// require_permission("old:code")` 这类注释掉的旧门会被当成现役强制点。
    遮字符串配括号：`format!("{}")` 与原始字符串里的花括号会把函数体边界算错，
    `#[test]` 剥离就会漏剥（把测试夹具算成生产）或多剥（把生产代码砍掉）。
    """
    no_comment: list[str] = []
    no_string: list[str] = []
    i, n = 0, len(src)
    while i < n:
        ch = src[i]
        # 原始字符串 r"…" / r#"…"# / br#"…"#：前缀不能是标识符的尾巴（for r"x" 除外）
        m = RAW_STR_RE.match(src, i)
        if m and not (i > 0 and (src[i - 1].isalnum() or src[i - 1] == '_')):
            j = i + m.end() - m.start()
            hashes = m.group(1) or ''
            terminator = '"' + hashes
            end = src.find(terminator, j)
            j = n if end < 0 else end + len(terminator)
            no_comment.append(src[i:j])
            no_string.append(' ' * (j - i))
            i = j
            continue
        if ch == '"':
            j = i + 1
            while j < n:
                if src[j] == '\\':
                    j += 2
                    continue
                if src[j] == '"':
                    j += 1
                    break
                j += 1
            else:
                j = n
            no_comment.append(src[i:j])
            no_string.append(' ' * (j - i))
            i = j
            continue
        if ch == '/' and i + 1 < n and src[i + 1] == '/':
            j = src.find('\n', i)
            j = n if j < 0 else j
            blank = ' ' * (j - i)
            no_comment.append(blank)
            no_string.append(blank)
            i = j
            continue
        if ch == '/' and i + 1 < n and src[i + 1] == '*':
            depth, j = 1, i + 2
            while j < n and depth > 0:
                if src.startswith('/*', j):
                    depth += 1
                    j += 2
                elif src.startswith('*/', j):
                    depth -= 1
                    j += 2
                else:
                    j += 1
            blank = ''.join(c if c == '\n' else ' ' for c in src[i:j])
            no_comment.append(blank)
            no_string.append(blank)
            i = j
            continue
        no_comment.append(ch)
        no_string.append(ch)
        i += 1
    return ''.join(no_comment), ''.join(no_string)


def _matching(text: str, idx: int, open_ch: str, close_ch: str) -> int:
    """从 idx 处的 open_ch 起配平，返回对应 close_ch 的下标；失败返回 -1。"""
    depth = 0
    j = idx
    while j < len(text):
        if text[j] == open_ch:
            depth += 1
        elif text[j] == close_ch:
            depth -= 1
            if depth == 0:
                return j
        j += 1
    return -1


def _split_args(argtext: str) -> list[str]:
    """按顶层逗号切参数。泛型尖括号里的逗号不切（Router<HashMap<K, V>>）。"""
    parts: list[str] = []
    depth = 0
    start = 0
    for i, ch in enumerate(argtext):
        prev = argtext[i - 1] if i else ''
        nxt = argtext[i + 1] if i + 1 < len(argtext) else ''
        if ch in '([{':
            depth += 1
        elif ch in ')]}':
            depth = max(0, depth - 1)
        elif ch == '<' and (prev.isalnum() or prev in '_>') and (nxt.isalnum() or nxt in '_&'):
            depth += 1
        elif ch == '>' and depth > 0 and prev != '-' and nxt != '=':
            depth -= 1
        elif ch == ',' and depth == 0:
            parts.append(argtext[start:i])
            start = i + 1
    parts.append(argtext[start:])
    return [p.strip() for p in parts]


def _param_names(params_text: str) -> list[str]:
    """参数清单 → 标识符清单（位置与参数位一一对应，非标识符位补空串）。"""
    names = []
    for part in _split_args(params_text):
        m = re.match(r'(?:mut\s+)?([A-Za-z_]\w*)\s*:', part)
        names.append(m.group(1) if m else '')
    return names


def _wrapper_defs(masked: str, struct_text: str) -> dict[str, set[int]]:
    """本文件里「把某个参数原样转给 BE 强制入口」的包装函数 → 该参数的位置。

    只认 body 里 `require_permission(code)` 这种**裸标识符实参**：这正是形态 b 的特征。
    调用点字面量由 _harvest 按位置取，因此不需要知道码长什么样。
    """
    out: dict[str, set[int]] = {}
    for m in FN_HEAD_RE.finditer(struct_text):
        open_idx = m.end() - 1
        close_idx = _matching(struct_text, open_idx, '(', ')')
        if close_idx < 0:
            continue
        names = _param_names(struct_text[open_idx + 1:close_idx])
        brace = struct_text.find('{', close_idx)
        if brace < 0:
            continue
        end = _matching(struct_text, brace, '{', '}')
        if end < 0:
            continue
        body = masked[brace:end]
        for func in BE_CALLS:
            for arg in _call_bodies(body, func):
                ident = arg.strip()
                if ident.isidentifier() and ident in names:
                    out.setdefault(m.group(1), set()).add(names.index(ident))
    return out


def _drop_ranges(struct_text: str) -> list[tuple[int, int]]:
    """测试代码区间：[#[cfg(test)] 到文件尾] 与每个 #[test] 函数体。

    2027-01 补：只砍 #[cfg(test)] 会漏掉「文件级 #[test]」——route_gate_ratchet.rs 用
    #[test] 断言迁移里该落哪些码，这些字面量被算成生产强制点，虚增了后端门。
    """
    m = CFG_TEST_RE.search(struct_text)
    if m:
        return [(m.start(), len(struct_text))]
    drops: list[tuple[int, int]] = []
    for tm in TEST_FN_RE.finditer(struct_text):
        fn = re.search(r'\bfn\s+\w+', struct_text[tm.end():])
        if not fn:
            continue
        brace = struct_text.find('{', tm.end() + fn.end())
        if brace < 0:
            continue
        end = _matching(struct_text, brace, '{', '}')
        if end < 0:
            continue
        drops.append((tm.start(), end + 1))
    return drops


def _apply_drops(text: str, drops: list[tuple[int, int]]) -> str:
    """把区间抹成空格（保持长度，便于两套视图共用同一组下标）。"""
    if not drops:
        return text
    out: list[str] = []
    pos = 0
    for start, end in sorted(drops):
        if end <= pos:
            continue
        start = max(start, pos)
        out.append(text[pos:start])
        out.append(' ' * (end - start))
        pos = end
    out.append(text[pos:])
    return ''.join(out)


def _strip_test_code(masked: str, struct_text: str) -> str:
    return _apply_drops(masked, _drop_ranges(struct_text))


def _module_code_map() -> dict:
    """ModuleCode::Mes => "mes"（以 shared-auth 的 as_str 为唯一真源）。"""
    path = os.path.join(ROOT, 'lib', 'shared-auth', 'src', 'permission.rs')
    try:
        text = open(path, encoding='utf-8', errors='replace').read()
    except OSError:
        return {}
    return {m.group(1): m.group(2)
            for m in re.finditer(r'ModuleCode::(\w+)\s*=>\s*"([a-z_]+)"', text)}


ENUM_MAP_RE = re.compile(
    r'\w+Permission::(\w+)\s*=>\s*\{?\s*SharedModulePermission::new\(\s*'
    r'ModuleCode::(\w+)\s*,\s*PermissionAction::(\w+)\s*\)')
ENUM_USE_RE = re.compile(r'\b\w*Permission::(\w+)')


def load_enum_permission_maps() -> tuple[dict, dict]:
    """枚举式权限校验 → 码。

    后端大量用 `check_permission(&pool, &claims, &ModulePermission::EquipmentWrite)`，
    码是从 `svc/<svc>/src/shared/permission.rs` 的 to_shared() 映射推出来的
    （`mes:write`），调用点本身没有字面量。只按字符串扫会漏掉整批校验，
    把"用模块级粗码加强制"误判成"从未使用"。

    返回 (per_svc, variant→codes)；per_svc 用于让同名 variant 走本服务的映射。
    """
    modmap = _module_code_map()
    per_svc: dict[str, dict[str, str]] = {}
    for path in _iter_files('svc', ('.rs',)):
        if not path.replace(os.sep, '/').endswith('src/shared/permission.rs'):
            continue
        svc = os.path.relpath(path, ROOT).split(os.sep)[1]
        try:
            text = open(path, encoding='utf-8', errors='replace').read()
        except OSError:
            continue
        table = {}
        for m in ENUM_MAP_RE.finditer(text):
            variant, module, action = m.group(1), m.group(2), m.group(3)
            table[variant] = f'{modmap.get(module, module.lower())}:{action.lower()}'
        per_svc[svc] = table
    variant_codes: dict[str, set] = {}
    for table in per_svc.values():
        for variant, code in table.items():
            variant_codes.setdefault(variant, set()).add(code)
    return per_svc, variant_codes


def _harvest(text: str, rel: str, svc_table: dict, wrappers: dict[str, set[int]],
             bucket_name: str, out: dict) -> None:
    """从「已遮注释 + 已剥测试」的源码收四种形态，写进 out 的四个桶。"""
    for m in SECURITY_ATTR_RE.finditer(text):
        for lit in LITERAL_RE.findall(m.group(1)):
            if CODE_RE.match(lit):
                out['annotations'].setdefault(lit, set()).add(rel)

    for func in BE_CALLS:
        for body in _call_bodies(text, func):
            # a) 直呼字面量
            for lit in LITERAL_RE.findall(body):
                if CODE_RE.match(lit):
                    out[bucket_name].setdefault(lit, set()).add(rel)
            # c) 枚举形式：&ModulePermission::EquipmentWrite / MesPermission::X.to_shared()
            for m in ENUM_USE_RE.finditer(body):
                variant = m.group(1)
                code = svc_table.get(variant)
                if code is None:
                    candidates = variant_codes_global().get(variant, set())
                    # 只在全局无歧义时兜底，避免把 a 服务的同名 variant 记到 b 服务
                    if len(candidates) != 1:
                        continue
                    code = next(iter(candidates))
                out[bucket_name].setdefault(code, set()).add(rel)

    # b) 包装函数间接传码：按登记的「码参数位」取实参
    for name, idxs in wrappers.items():
        for args_text in _call_bodies(text, name):
            parts = _split_args(args_text)
            for idx in idxs:
                if idx >= len(parts):
                    continue
                for lit in LITERAL_RE.findall(parts[idx]):
                    if CODE_RE.match(lit):
                        out[bucket_name].setdefault(lit, set()).add(rel)

    # d) 模块级门：只记模块名，不当码
    for func in MODULE_GATE_CALLS:
        for body in _call_bodies(text, func):
            for lit in MODULE_NAME_RE.findall(body):
                if re.fullmatch(r'[a-z][a-z0-9_\-]*', lit):
                    out['module_gates'].setdefault(lit, set()).add(rel)


_VARIANT_CACHE: dict[str, set] = {}


def variant_codes_global() -> dict[str, set]:
    """variant → 码集合（跨服务）；给 _harvest 用，避免每个文件重算一遍映射。"""
    if not _VARIANT_CACHE:
        _, variant_codes = load_enum_permission_maps()
        _VARIANT_CACHE.update(variant_codes)
    return _VARIANT_CACHE


def scan_backend() -> dict:
    """扫描 BE 强制点。test 代码单独统计，不进门禁；OpenAPI 注解另算一类。"""
    per_svc, _ = load_enum_permission_maps()
    files = list(_iter_files('svc', ('.rs',))) + list(_iter_files('lib', ('.rs',)))

    # 第一遍：遮注释、剥测试代码，并收集包装函数（name → 转发参数位）。
    # 包装函数可能定义在别的文件（lib 里定义、svc 里调用），所以必须先全仓扫一遍。
    prepared: list[tuple[str, str, str]] = []
    wrappers: dict[str, set[int]] = {}
    for path in files:
        try:
            raw = open(path, encoding='utf-8', errors='replace').read()
        except OSError:
            continue
        rel = os.path.relpath(path, ROOT)
        is_test = '/tests/' in '/' + rel or rel.endswith('_test.rs') or 'tests.rs' in rel
        masked, struct_text = _mask_source(raw)
        if not is_test:
            drops = _drop_ranges(struct_text)
            masked = _apply_drops(masked, drops)
            struct_text = _apply_drops(struct_text, drops)
        prepared.append((rel, masked, 'test' if is_test else 'prod'))
        if not is_test:
            # 只在生产代码里登记包装函数：测试文件里的同名 helper 不该影响生产解析
            for name, idxs in _wrapper_defs(masked, struct_text).items():
                wrappers.setdefault(name, set()).update(idxs)

    out = {'prod': {}, 'test': {}, 'annotations': {}, 'module_gates': {}}
    for rel, masked, bucket_name in prepared:
        svc = rel.split(os.sep)[1] if rel.startswith('svc' + os.sep) else ''
        _harvest(masked, rel, per_svc.get(svc, {}), wrappers, bucket_name, out)

    return {
        'prod': {k: sorted(v) for k, v in out['prod'].items()},
        'test': {k: sorted(v) for k, v in out['test'].items()},
        'annotations': {k: sorted(v) for k, v in out['annotations'].items()},
        'module_gates': {k: sorted(v) for k, v in out['module_gates'].items()},
    }


def load_fe_declared() -> set:
    """FE 声明口径：permissions.ts 的 generated 块。

    该块与迁移的一致性由 scripts/ci/gen-permissions.mjs --check 保证（lefthook
    perm-codegen 钩子），所以离线时可以用它代表「迁移里的码」。
    """
    if not os.path.exists(FE_PERMISSIONS_TS):
        return set()
    text = open(FE_PERMISSIONS_TS, encoding='utf-8', errors='replace').read()
    begin = text.find('// <generated:core-permission-codes')
    end = text.find('// </generated:core-permission-codes')
    block = text[begin:end] if begin >= 0 and end > begin else text
    return {c for c in re.findall(r"'([a-z][a-z0-9_:\-]+)'", block) if CODE_RE.match(c)}


# 权威 schema 是 `public`（2026-12-13 生产库只读实测：public.core_permissions 1636 行、
# iam.core_permissions 0 行；public.core_menus 509 行、iam.core_menus 表不存在）。
# `iam` 侧是早期归位尝试留下的副本，可能是空表。裁决分三档，不静默选：
#   只有一份存在 → 用它；一份空副本 + 一份有数据 → 用有数据的那份并标注；
#   两份都非空且行数不同（真漂移）→ 落 error，要求人工确认后用 --db-schema 指权威。
SCHEMA_CANDIDATES = ('iam', 'public')
AUTHORITATIVE_SCHEMA = 'public'


def resolve_relation_schema(table: str, counts: dict[str, int],
                            code_sets: dict[str, set[str]] | None = None) -> tuple[str | None, str | None, str]:
    """裁决同名表的权威 schema。

    counts = {schema: 行数}，只含「实际存在且可读」的表；code_sets 可选，{schema: 码集合}，
    只有带 code 列的表才提供。
    返回 (schema, error, note)：
      - 只有一份存在且非空 → (该份, None, 'unique')；
      - 只有一份存在但 0 行 → (None, 错误文本, 'empty_tables')，不把空表当权威；
      - 一份 0 行（空副本）+ 另一份有数据 → (有数据的一份, None, 'dual_copy' / 'dual_copy_fallback')；
      - 两份都非空且行数不同 → (None, 错误文本, 'dual_copy_conflict')；
      - 两份都非空、行数相同但码集合不同 → (None, 错误文本, 'dual_copy_conflict')；
        影子表最常见的就是「补 N 条又删 N 条」，count 不动而码集不同，只比行数会把影子码集当权威；
      - 两份都为空 → (None, 错误文本, 'empty_tables')；
      - 两份同数同码 → (public, None, 'ambiguous_same_rows')。
    dual_copy_conflict 一律落 error，不得回退到任何一份——脚本无权替人挑权威。
    已人工确认权威时用 --db-schema 强制指定，直接绕过本裁决。
    """
    if not counts:
        return None, f'{table} 在 {"/".join(SCHEMA_CANDIDATES)} 均不存在或不可读', 'missing'
    if len(counts) == 1:
        only = next(iter(counts))
        if counts[only] == 0:
            # 只剩一份且是空表：报 ok 的话下游会把全部 BE 码算成「权威里没有」，红得看不出真因
            return None, f'{table} 只有 {only} 一份且是空表（{only}=0），无法判定权威', 'empty_tables'
        return only, None, 'unique'
    detail = ' / '.join(f'{s}={n}' for s, n in sorted(counts.items()))
    nonzero = [s for s, n in counts.items() if n > 0]
    if len(nonzero) == 1:
        # 一份为空副本、另一份有数据（2026-12-13 生产库形态 iam=0 / public=1636）
        pick = nonzero[0]
        kind = 'dual_copy' if pick == AUTHORITATIVE_SCHEMA else 'dual_copy_fallback'
        return pick, None, f'{kind}({detail})'
    if not nonzero:
        return None, f'{table} 在 {"/".join(SCHEMA_CANDIDATES)} 两份都是空表（{detail}），无法判定权威', 'empty_tables'
    if len(set(counts.values())) > 1:
        return None, (
            f'{table} 在 {"/".join(SCHEMA_CANDIDATES)} 两份都非空且行数不同（{detail}），'
            '禁止静默选一；请先确认权威 schema，再以 --db-schema 显式指定'
        ), 'dual_copy_conflict'
    # 行数相同还不够：影子表最常见的形态是「补 N 条又删 N 条」，count 不动而码集不同。
    # 只看行数会把影子表的码集当权威，再据此把错的 annotation 基线写出去。
    if code_sets and all(s in code_sets for s in counts):
        left, right = (code_sets[s] for s in sorted(counts))
        if left != right:
            return None, (
                f'{table} 在 {"/".join(SCHEMA_CANDIDATES)} 行数相同（{detail}）但码集合不同'
                f'（各自独有 {len(left - right)} / {len(right - left)} 条），'
                '禁止静默选一；请先确认权威 schema，再以 --db-schema 显式指定'
            ), 'dual_copy_conflict'
    return AUTHORITATIVE_SCHEMA, None, f'ambiguous_same_rows({detail})'


def _probe_relation_counts(dsn: str, table: str) -> tuple[dict[str, int], str | None]:
    """探测 table 在 iam / public 下的存在性与行数。

    行数取不到的 schema 直接报错——「无权读」不能当成「不存在」，否则又回到静默取一份。
    """
    sql = ("select n.nspname from pg_class c join pg_namespace n on n.oid = c.relnamespace "
           f"where c.relkind in ('r', 'p') and c.relname = '{table}' "
           f"and n.nspname in ({', '.join(repr(s) for s in SCHEMA_CANDIDATES)}) "
           'order by 1')
    try:
        out = subprocess.run(['psql', dsn, '-Atc', sql], capture_output=True, text=True, timeout=60)
    except (FileNotFoundError, OSError) as exc:
        # psql 不在 PATH 时不能裸 traceback（契约里「要求连库但拿不到结论」是 rc=2）
        return {}, f'psql 不可用：{exc}'
    if out.returncode != 0:
        return {}, out.stderr.strip()[:400]
    counts: dict[str, int] = {}
    for schema in (line.strip() for line in out.stdout.splitlines()):
        if schema not in SCHEMA_CANDIDATES:
            continue
        try:
            cnt = subprocess.run(
                ['psql', dsn, '-Atc', f'select count(*) from {schema}.{table}'],
                capture_output=True, text=True, timeout=60,
            )
        except (FileNotFoundError, OSError) as exc:
            return {}, f'psql 不可用：{exc}'
        if cnt.returncode != 0:
            return {}, f'{schema}.{table} 不可读：{cnt.stderr.strip()[:300]}'
        try:
            counts[schema] = int(cnt.stdout.strip())
        except ValueError:
            return {}, f'{schema}.{table} count 输出无法解析：{cnt.stdout.strip()[:120]!r}'
    return counts, None


def _probe_relation_codes(dsn: str, schema: str, table: str) -> tuple[set[str] | None, str | None]:
    """取某一份表的 code 集合，用于「行数相同但码集不同」的判定。读不到就报错，不回退。"""
    try:
        out = subprocess.run(
            ['psql', dsn, '-Atc', f'select code from {schema}.{table} order by 1'],
            capture_output=True, text=True, timeout=60,
        )
    except (FileNotFoundError, OSError) as exc:
        return None, f'psql 不可用：{exc}'
    if out.returncode != 0:
        return None, f'{schema}.{table} 不可读：{out.stderr.strip()[:300]}'
    return {line.strip() for line in out.stdout.splitlines() if line.strip()}, None


def _db_schema_label(schema: str, note: str, forced: bool) -> str:
    if forced:
        return f'{schema}(强制)'
    return schema if note == 'unique' else f'{schema}({note})'


def load_db_codes(dsn: str | None, force_schema: str | None = None) -> tuple[set, str | None, str, str | None]:
    """返回 (codes, error, state, schema_label)。"""
    if not dsn:
        return set(), None, 'none', None
    if force_schema:
        try:
            out = subprocess.run(
                ['psql', dsn, '-Atc', f'select code from {force_schema}.core_permissions order by 1'],
                capture_output=True, text=True, timeout=60,
            )
        except Exception as exc:  # noqa: BLE001
            return set(), str(exc), 'error', None
        if out.returncode != 0:
            return set(), out.stderr.strip()[:400], 'error', None
        return ({line.strip() for line in out.stdout.splitlines() if line.strip()}, None, 'ok',
                _db_schema_label(force_schema, 'unique', True))
    counts, probe_err = _probe_relation_counts(dsn, 'core_permissions')
    if probe_err:
        return set(), probe_err, 'error', None
    # 两份都在时先把码集取出来：「同数不同码」只有比码集才看得见
    # 两份都在、且行数相同才值得再取码集：行数不同已经能判冲突，省掉两次往返
    # （pre-push 的 perm-3way-db 要等这几次 psql）。
    code_sets: dict[str, set[str]] = {}
    if len(counts) > 1 and len(set(counts.values())) == 1:
        for s in sorted(counts):
            got, err = _probe_relation_codes(dsn, s, 'core_permissions')
            if err:
                return set(), err, 'error', None
            code_sets[s] = got
    schema, schema_err, note = resolve_relation_schema('core_permissions', counts, code_sets or None)
    if schema_err or not schema:
        return set(), schema_err, 'error', None
    if schema in code_sets:
        return code_sets[schema], None, 'ok', _db_schema_label(schema, note, False)
    try:
        out = subprocess.run(
            ['psql', dsn, '-Atc', f'select code from {schema}.core_permissions order by 1'],
            capture_output=True, text=True, timeout=60,
        )
    except Exception as exc:  # noqa: BLE001
        return set(), str(exc), 'error', None
    if out.returncode != 0:
        return set(), out.stderr.strip()[:400], 'error', None
    return ({line.strip() for line in out.stdout.splitlines() if line.strip()}, None, 'ok',
            _db_schema_label(schema, note, False))


def load_menu_permissions(dsn: str, force_schema: str | None = None) -> tuple[set, str | None]:
    if force_schema:
        schema = force_schema
    else:
        counts, probe_err = _probe_relation_counts(dsn, 'core_menus')
        if probe_err:
            return set(), probe_err
        schema, schema_err, _ = resolve_relation_schema('core_menus', counts)
        if schema_err or not schema:
            return set(), schema_err
    sql = (f"select distinct permissions->>'permission' from {schema}.core_menus "
           "where deleted_at is null and coalesce(permissions->>'permission','') <> ''")
    try:
        out = subprocess.run(['psql', dsn, '-Atc', sql], capture_output=True, text=True, timeout=60)
    except (FileNotFoundError, OSError) as exc:
        return set(), f'psql 不可用：{exc}'
    if out.returncode != 0:
        return set(), out.stderr.strip()[:400]
    return {line.strip() for line in out.stdout.splitlines() if line.strip()}, None


def pending_migration_versions(dsn: str | None) -> list[str]:
    """库里没有、但仓库里已入库的迁移版本。

    存在时说明「BE 用了但库里没有」很可能是本地库没跟上团队合并，而不是代码写错。
    只读 public._sqlx_migrations 与本目录文件名，不连库也不改库。
    """
    if not dsn:
        return []
    try:
        out = subprocess.run(
            ['psql', dsn, '-Atc', 'select coalesce(max(version), 0) from public._sqlx_migrations'],
            capture_output=True, text=True, timeout=30,
        )
    except Exception:  # noqa: BLE001
        return []
    if out.returncode != 0:
        return []
    applied = out.stdout.strip()
    if not applied.isdigit():
        return []
    applied_max = int(applied)
    try:
        names = sorted(os.listdir(MIGRATIONS_DIR))
    except OSError:
        return []
    return [m.group(1) for m in (re.match(r'^(\d{14})_.+\.sql$', n) for n in names)
            if m and int(m.group(1)) > applied_max]


def audit(dsn: str | None, force_schema: str | None = None) -> dict:
    be = scan_backend()
    fe = load_fe_declared()
    db, db_err, db_state, db_schema = load_db_codes(dsn, force_schema)

    # 离线：拿 FE 生成块当权威代理（它 ≡ 迁移）
    authority = db if db_state == 'ok' else fe
    authority_label = 'db' if db_state == 'ok' else 'fe_generated(from migrations)'

    be_codes = set(be['prod'])
    report = {
        'authority': authority_label,
        'db_state': db_state,
        'db_error': db_err,
        'db_schema': db_schema,
        'counts': {
            'authority': len(authority),
            'be_prod': len(be_codes),
            'be_test': len(be['test']),
            'fe_declared': len(fe),
        },
        'be_calls': {},
        'gaps': {},
    }
    report['be_calls'] = {k: len(v) for k, v in sorted(be['prod'].items())}
    # 模块级门（require_module_access/write）覆盖的模块名。它们不是码，但决定了这些模块
    # 的细码在运行时是否生效——下面「库里存在但 BE 从不校验」的提示必须结合它读。
    report['module_gates'] = be['module_gates']
    report['counts']['be_module_gates'] = len(be['module_gates'])
    # 注解码 → 出处文件（只用于门禁输出归因，不参与判定）
    report['annotation_sources'] = {k: v for k, v in sorted(be['annotations'].items())}

    report['gaps']['be_missing_in_authority'] = sorted(be_codes - authority)
    report['gaps']['fe_missing_in_authority'] = sorted(fe - authority)
    report['gaps']['authority_missing_in_fe'] = sorted(authority - fe)
    report['gaps']['authority_unused_by_be'] = sorted(authority - be_codes)
    # OpenAPI 注解里的权限清单也要能对上库；对不上属文档漂移（不阻断，但会误导前端与联调）
    ann = set(be['annotations'])
    report['counts']['be_annotations'] = len(ann)
    ann_drift = ann - authority
    baseline = load_annotation_baseline()
    # 基线里的码若已进库（后来补了权限），自动不算漂移——基线只会自然收缩
    known = {c for c in ann_drift if c in baseline}
    report['gaps']['annotations_missing_in_authority'] = sorted(ann_drift)  # 兼容旧字段：全量
    report['gaps']['annotations_new_drift'] = sorted(ann_drift - known)
    report['gaps']['annotations_stale_baseline'] = sorted(baseline - ann_drift)
    report['counts']['annotations_known_drift'] = len(known)
    report['counts']['annotations_baseline'] = len(baseline)

    if db_state == 'ok':
        # 「能写不能读」：同资源有 create/update/delete 却没有任何 read。
        # 不是硬错误（有些写操作没有列表页），但科目表这种就是真缺口，列出来供人工判读。
        sql = r'''
            with split as (
              select (regexp_match(code, '^(.*):(read|create|update|delete|write|approve|export|import|view|list|manage)$'))[1] as res,
                     (regexp_match(code, '^(.*):(read|create|update|delete|write|approve|export|import|view|list|manage)$'))[2] as act
                from public.core_permissions
            )
            select res from split where res is not null group by res
            having count(*) filter (where act in ('create','update','delete')) > 0
               and count(*) filter (where act = 'read') = 0
            order by 1
        '''
        out = subprocess.run(['psql', dsn, '-Atc', sql], capture_output=True, text=True, timeout=60)
        if out.returncode == 0:
            report['gaps']['write_without_read'] = [x for x in out.stdout.split() if x]

        menus, menu_err = load_menu_permissions(dsn, force_schema)
        if menu_err:
            report['menu_error'] = menu_err
        else:
            report['counts']['menu_permissions'] = len(menus)
            report['gaps']['menu_missing_in_db'] = sorted(menus - db)
    return report


def git_worktree_marks() -> dict:
    """相对路径 → 工作区状态标签。只用于把门禁红项归因到「谁的工作区」，不参与判定。"""
    try:
        out = subprocess.run(['git', '-C', ROOT, 'status', '--porcelain'],
                             capture_output=True, text=True, timeout=120)
    except (OSError, subprocess.SubprocessError):
        return {}
    if out.returncode != 0:
        return {}
    marks = {}
    for line in out.stdout.splitlines():
        if len(line) < 4:
            continue
        xy, path = line[:2], line[3:].strip().strip('"')
        if ' -> ' in path:  # 重命名取新路径
            path = path.split(' -> ', 1)[1]
        if xy == '??':
            marks[path] = '未跟踪'
        elif xy[0] != ' ':
            marks[path] = '已 staged，未提交'
        elif xy[1] != ' ':
            marks[path] = '工作区已改，未暂存'
    return marks


def load_annotation_baseline() -> set[str]:
    """读已知文档漂移基线的码集合；文件不存在即视为空（首次播种）。"""
    if not os.path.exists(ANNOTATION_BASELINE):
        return set()
    try:
        with open(ANNOTATION_BASELINE, encoding='utf-8') as fh:
            data = json.load(fh)
    except (json.JSONDecodeError, OSError) as exc:
        print(f'[PERM] 警告: 注解基线读不出来（{exc}），按空处理', file=sys.stderr)
        return set()
    codes: set[str] = set()
    for key in ('known_codes',):
        codes.update(data.get(key) or [])
    for group in (data.get('by_reason') or {}).values():
        codes.update(group or [])
    return codes


def classify_annotation_drift(code: str, authority: set[str]) -> str:
    """给每条第漂移归个原因，便于基线里按类收缩。"""
    mods = {c.split(':', 1)[0] for c in authority}
    parts = code.split(':')
    mod = parts[0]
    if mod not in mods:
        # 下划线/连字符互换后能命中 → 纯前缀笔误
        alt = mod.replace('_', '-')
        if alt in mods:
            return 'prefix_alias'
        return f'unknown_module:{mod}'
    if len(parts) >= 2:
        res = parts[1]
        same_res = [c for c in authority if c.startswith(f'{mod}:{res}:') or c == f'{mod}:{res}']
        if same_res:
            return 'action_mismatch'
    return 'resource_mismatch'


def print_report(r: dict) -> None:
    tag = '[PERM]'
    print(f'{tag} 权威口径 = {r["authority"]}')
    if r.get('db_schema'):
        print(f'{tag} DB schema = {r["db_schema"]}')
    c = r['counts']
    print(f'{tag} 计数: 权威 {c["authority"]} / BE 生产 {c["be_prod"]} / BE 测试 {c["be_test"]}'
          f' / FE 声明 {c["fe_declared"]}'
          + (f' / 菜单权限 {c["menu_permissions"]}' if 'menu_permissions' in c else ''))
    gates = sorted((r.get('module_gates') or {}).keys())
    if gates:
        print(f'{tag} 模块级门（require_module_access/write，{len(gates)} 个模块名）：'
              + ', '.join(gates[:30]) + (' …' if len(gates) > 30 else ''))
        print(f'{tag} 说明：被模块门覆盖的模块，其细码由「模块内任一权限」兜底，'
              f'不逐个出现在 BE 生产计数里属正常')
    # 菜单维度没跑成时不能静默：否则「菜单引用了不存在的权限码」整个维度消失，报告还照样 PASS
    if r.get('menu_error'):
        print(f'{tag} 菜单维度未校验：{r["menu_error"]}')
    g = r['gaps']
    keys = [
        ('be_missing_in_authority', 'BE 用了但库里没有（非超管恒 403，最高危）'),
        ('fe_missing_in_authority', 'FE 声明了但库里没有'),
        ('authority_missing_in_fe', '库里有但 FE 生成块没有（gen-permissions 漂移）'),
        ('menu_missing_in_db', '菜单引用了不存在的权限码'),
        ('annotations_new_drift',
         'OpenAPI 注解新增的、库里也没有、且不在基线里的码（会 FAIL；真实鉴权看 require/check_permission）'),
        ('write_without_read', '同资源有写无读（能改不能看，需人工判读）'),
    ]
    for k, label in keys:
        vals = g.get(k) or []
        if vals:
            print(f'\n### {label} — {len(vals)} 项')
            for v in vals[:60]:
                print(f'  - {v}')
            if len(vals) > 60:
                print(f'  … 其余 {len(vals) - 60} 项见 --json')
    known_drift = r['counts'].get('annotations_known_drift')
    if known_drift:
        print(f'\n### OpenAPI 注解已知文档漂移 — {known_drift} 项（基线登记，不阻断）')
        print('  权威 = core_permissions；注解只是文档声明，不参与鉴权。收缩办法见 baseline 文件头部。')
    stale = g.get('annotations_stale_baseline') or []
    if stale:
        print(f'\n### 注解基线里已不存在的码 — {len(stale)} 项（可跑 --update-annotation-baseline 收缩）')

    unused = g.get('authority_unused_by_be') or []
    gate_set = set(gates)
    covered = [c for c in unused if c.split(':')[0] in gate_set]
    print(f'\n### 库里存在但 BE 从不校验 — {len(unused)} 项'
          f'（其中 {len(covered)} 项属模块级门覆盖模块，仅有码无精确门；含菜单/前端专用码，仅提示）')
    for v in unused[:10]:
        print(f'  - {v}')
    if len(unused) > 10:
        print(f'  … 其余 {len(unused) - 10} 项见 --json')


def selftest() -> int:
    """反证三处纯解析：`_call_bodies` / `_strip_test_modules` / 注解正则。

    这条门禁的失败形态是「静默」的：BE 写了库里没有的码，非超管永远 403；
    解析若把测试夹具算成生产强制点，或把 `#[cfg(test)]` 段当生产代码，
    报出来的缺失清单就全是噪音，真问题被埋掉（实测 13 条里 9 条是夹具）。
    """
    bad: list[str] = []

    one = list(_call_bodies('let ok = require_permission("iam:users_read")?;', 'require_permission'))
    if len(one) != 1 or '"iam:users_read"' not in one[0]:
        bad.append(f'单层调用未取到字面量：{one}')

    nested = list(_call_bodies('require_permission(check(perm("x")));', 'require_permission'))
    if not nested or 'check(perm("x"))' not in nested[0]:
        bad.append(f'嵌套括号未配平：{nested}')

    defined = list(_call_bodies('pub fn require_permission(p: &str) -> bool { true }', 'require_permission'))
    if defined:
        bad.append(f'函数定义被当成调用点：{defined}')

    raw = 'fn prod() { require_permission("mes:orders_read"); }\n#[cfg(test)]\nmod tests { require_permission("data:read"); }'
    stripped = _strip_test_modules(raw)
    if 'mes:orders_read' not in stripped:
        bad.append('#[cfg(test)] 前面的生产代码被连带砍掉')
    if 'data:read' in stripped:
        bad.append('#[cfg(test)] 之后的测试夹具未被剥离')

    clean = 'fn prod() { require_permission("mes:orders_read"); }'
    if _strip_test_modules(clean) != clean:
        bad.append('无 #[cfg(test)] 的文件被改动')

    anno = SECURITY_ATTR_RE.search('security(("BearerAuth" = ["iam:users_read", "iam:users_write"]))')
    if not anno:
        bad.append('OpenAPI security 注解未匹配')
    else:
        lits = [x for x in LITERAL_RE.findall(anno.group(1)) if CODE_RE.match(x)]
        if lits != ['iam:users_read', 'iam:users_write']:
            bad.append(f'注解里的权限码提取错误：{lits}')

    if CODE_RE.match('not-a-code'):
        bad.append('未带冒号的字符串被判成权限码')

    _S = {'core:read', 'erp:read'}
    schema_cases = [
        ({'iam': 1636}, None, ('iam', None, 'unique')),
        ({'public': 1636}, None, ('public', None, 'unique')),
        ({}, None, (None, 'err', 'missing')),
        # 只剩一份但是空表：不把空表当权威（否则全部 BE 码被算成「权威里没有」）
        ({'public': 0}, None, (None, 'err', 'empty_tables')),
        # 同数同码才是真·双份：取权威 public
        ({'iam': 1636, 'public': 1636}, {'iam': _S, 'public': _S}, ('public', None, 'ambiguous_same_rows')),
        # 反证：同数但码集不同（影子表补 N 删 N，count 不动）→ 必须报错，禁止静默取 public
        ({'iam': 1636, 'public': 1636},
         {'iam': {'core:read', 'erp:read', 'wms:read'}, 'public': _S}, (None, 'err', 'dual_copy_conflict')),
        # 反证：iam 是空副本、public 有数据（2026-12-13 生产库实测形态）→ 取 public 且不报错
        ({'iam': 0, 'public': 1636}, None, ('public', None, 'dual_copy')),
        # 反向：public 空、iam 有数据 → 取 iam（有数据的一份），档位要能看出不是正常态
        ({'iam': 1636, 'public': 0}, None, ('iam', None, 'dual_copy_fallback')),
        # 两份都为空：不假装选了一份，落 error
        ({'iam': 0, 'public': 0}, None, (None, 'err', 'empty_tables')),
        # 反证：两份都非空且行数不同（真漂移）→ 必须报错，禁止静默选大
        ({'iam': 1635, 'public': 1636}, None, (None, 'err', 'dual_copy_conflict')),
        ({'iam': 1636, 'public': 1635}, None, (None, 'err', 'dual_copy_conflict')),
    ]
    for counts, code_sets, (want_schema, want_err, want_kind) in schema_cases:
        got_schema, got_err, kind = resolve_relation_schema('core_permissions', counts, code_sets)
        if got_schema != want_schema:
            bad.append(f'schema 裁决错误 {counts}：得到 {got_schema}，期望 {want_schema}')
        if (got_err is None) != (want_err is None):
            bad.append(f'schema 报错口径错误 {counts}：得到 {got_err}')
        if want_kind not in kind:
            bad.append(f'schema 裁决档位错误 {counts}：{kind} vs {want_kind}')
        if want_kind == 'dual_copy_conflict':
            if not (got_err and '禁止静默选一' in got_err and '--db-schema' in got_err):
                bad.append(f'真漂移错误文本不合格 {counts}：{got_err!r}（要求写明禁止静默选一 + --db-schema）')

    # ---- 2027-01 补：形态 b（包装间接传码）/ 形态 d（模块门）+ 注释与 #[test] 剥离 ----
    wrap_src = (
        'fn guarded(state: &AppState, code: &\'static str, router: Router<AppState>) -> Router<AppState> {\n'
        '    router.layer(axum::middleware::from_fn(require_permission(code)))\n'
        '}\n'
        'fn routes(s: &AppState) -> Router<AppState> {\n'
        '    guarded(s, "bi:dashboard:read", Router::new())\n'
        '}\n'
    )
    w_masked, w_struct = _mask_source(wrap_src)
    w_defs = _wrapper_defs(w_masked, w_struct)
    if w_defs.get('guarded') != {1}:
        bad.append(f'包装函数的码参数位识别错误：{w_defs}')
    probe = {'prod': {}, 'test': {}, 'annotations': {}, 'module_gates': {}}
    _harvest(w_masked, 'svc/analytics/src/routes.rs', {}, w_defs, 'prod', probe)
    if 'bi:dashboard:read' not in probe['prod']:
        bad.append('间接传码（guarded 包装）未被采集')
    if probe['module_gates']:
        bad.append('包装调用被误记成模块级门')

    # 反证：裸变量实参（require_permission(code)）本身不能产出码，码只能来自调用点字面量
    var_probe = {'prod': {}, 'test': {}, 'annotations': {}, 'module_gates': {}}
    _harvest(_mask_source('fn g(code: &str) { require_permission(code); }')[0],
             'svc/x/src/r.rs', {}, {}, 'prod', var_probe)
    if var_probe['prod']:
        bad.append(f'裸变量实参被误当成权限码：{sorted(var_probe["prod"])}')

    # 反证：注释掉的旧门不算现役强制点
    cmt_src = ('// require_permission("legacy:read")\n'
               '/* require_permission("legacy2:read") */\n'
               'fn prod() { require_permission("mes:read"); }')
    cmt_probe = {'prod': {}, 'test': {}, 'annotations': {}, 'module_gates': {}}
    _harvest(_mask_source(cmt_src)[0], 'svc/x/src/r.rs', {}, {}, 'prod', cmt_probe)
    if {'legacy:read', 'legacy2:read'} & set(cmt_probe['prod']):
        bad.append('注释里的权限码被当成强制点')
    if 'mes:read' not in cmt_probe['prod']:
        bad.append('遮注释后生产代码里的码丢失')

    # 反证：文件级 #[test]（route_gate_ratchet.rs 形态）里的码不算生产门
    t_src = ('#[test]\nfn declares() {\n    assert!(MIGRATION.contains("system:automation:read"));\n}\n'
             'fn prod() { require_permission("mes:read"); }')
    t_masked, t_struct = _mask_source(t_src)
    t_clean = _apply_drops(t_masked, _drop_ranges(t_struct))
    if 'system:automation:read' in t_clean:
        bad.append('#[test] 函数体未被剥离（测试夹具被算成生产门）')
    if 'mes:read' not in t_clean:
        bad.append('#[test] 剥离把生产代码一起砍了')

    # 形态 d：模块级门记模块名、不当码
    gate_probe = {'prod': {}, 'test': {}, 'annotations': {}, 'module_gates': {}}
    _harvest(_mask_source('.layer(axum::middleware::from_fn(require_module_access("bi")))')[0],
             'svc/analytics/src/routes.rs', {}, {}, 'prod', gate_probe)
    if 'bi' not in gate_probe['module_gates']:
        bad.append('模块级门未记账（require_module_access("bi")）')
    if gate_probe['prod']:
        bad.append(f'模块名被当成权限码：{sorted(gate_probe["prod"])}')

    # 泛型里的逗号不能当参数分隔（否则包装函数的参数位会错位）
    if _split_args('Router<HashMap<String, String>>, "x"')[-1] != '"x"':
        bad.append('泛型里的逗号被当成参数分隔')

    if bad:
        print('[PERM] SELFTEST FAIL', file=sys.stderr)
        for b in bad:
            print(f'  - {b}', file=sys.stderr)
        return 1
    print('[PERM] SELFTEST PASS：调用体括号配平 / 定义跳过 / cfg(test) 与 #[test] 剥离 / 注释遮除'
          ' / 注解与码形态 / 包装间接传码（含裸变量不造假码）/ 模块级门记账 / 泛型逗号'
          ' / schema 裁决（唯一·唯一空表报错·空副本取有数据一份·同数同码取 public'
          '·同数不同码报错·双非空不同数报错·两空报错）')
    return 0


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument('--dsn')
    ap.add_argument('--verify-db', action='store_true', help='要求连库（无 DSN 即失败）')
    ap.add_argument('--db-schema', choices=SCHEMA_CANDIDATES,
                    help='显式指定 core_* 表所在 schema（人工确认真实权威后使用，跳过探测）')
    ap.add_argument('--gate', action='store_true')
    ap.add_argument('--json', action='store_true')
    ap.add_argument('--update-annotation-baseline', action='store_true',
                    help='把当前注解漂移重新播种为基线（仅确认过"不该改注解"时使用）')
    args = ap.parse_args()

    dsn = args.dsn or os.environ.get('TOPEMS_AUDIT_DSN')
    if args.verify_db and not dsn:
        print('[PERM] FAIL: 要求连库但没有 DSN（--dsn / TOPEMS_AUDIT_DSN）', file=sys.stderr)
        return 2

    r = audit(dsn, args.db_schema)

    if args.update_annotation_baseline:
        authority_note = r['authority']
        drift = r['gaps'].get('annotations_missing_in_authority') or []
        # 分类需要权威码集合，这里重建一次（audit 内部已算过，但不外传，成本可接受）
        # 必须带上 --db-schema：否则「双份冲突 → 用 --db-schema 指权威」这条逃生口
        # 会在写基线时又裸探测一次、再冲突，把 codes 变成空集，全部码被归成「库里没有」。
        codes = load_db_codes(dsn, args.db_schema)[0] if r['db_state'] == 'ok' else load_fe_declared()
        by_reason: dict[str, list[str]] = {}
        for c in drift:
            by_reason.setdefault(classify_annotation_drift(c, codes), []).append(c)
        payload = {
            '_comment': (
                'OpenAPI 注解里的权限码不在 core_permissions 里 = 文档漂移，不参与鉴权。'
                '本文件是"已知漂移"基线：audit_permission_consistency.py --gate 只挡新增。'
                '收缩方式：① 注解改成库里真码（改完重跑 --update-annotation-baseline）；'
                '② 或者在库里补该码（真要用就更该 seed 权限）。'
            ),
            'authority': authority_note,
            'updated_at': __import__('datetime').date.today().isoformat(),
            'total': len(drift),
            'by_reason': {k: sorted(v) for k, v in sorted(by_reason.items())},
        }
        os.makedirs(os.path.dirname(ANNOTATION_BASELINE), exist_ok=True)
        with open(ANNOTATION_BASELINE, 'w', encoding='utf-8') as fh:
            json.dump(payload, fh, ensure_ascii=False, indent=2)
            fh.write('\n')
        print(f'[PERM] 注解基线已写入 {os.path.relpath(ANNOTATION_BASELINE, ROOT)}（{len(drift)} 条）')
        return 0

    if args.json:
        print(json.dumps(r, ensure_ascii=False, indent=2))
    else:
        print_report(r)

    if not args.gate:
        return 0

    if r['db_state'] == 'error':
        err = r['db_error'] or ''
        # rc=2 = 「要求连库但拿不到有效结论」：既含连不上，也含「权威归属未定」（双份冲突）。
        # 分开说，免得值班看到「连库失败」先去查网络口令，真因却是裁决没结论。
        kind = '权威判定失败（非连库）' if ('禁止静默选一' in err or '无法判定权威' in err) else '连库失败'
        print(f'\n[GATE] FAIL: {kind}：{err}', file=sys.stderr)
        return 2
    if r.get('menu_error'):
        print(f'\n[GATE] FAIL: 菜单维度未校验：{r["menu_error"]}', file=sys.stderr)
        return 2

    blocking = []
    for key in ('be_missing_in_authority', 'fe_missing_in_authority',
                'authority_missing_in_fe', 'menu_missing_in_db'):
        vals = r['gaps'].get(key) or []
        if vals:
            blocking.append(f'{key}={len(vals)}')
    if blocking:
        print('\n[GATE] FAIL: ' + '/'.join(blocking), file=sys.stderr)
        # 本地库落后 ≠ 代码写错。否则只能靠人去比对「库里没有」到底是漏播种还是没跑迁移。
        pending = pending_migration_versions(dsn) if r['gaps'].get('be_missing_in_authority') else []
        if pending:
            print(f'  疑似本地库落后：{len(pending)} 个迁移未应用（最新 {pending[-1]}），'
                  '库里自然缺这些码。', file=sys.stderr)
            print('  先 `bash scripts/migrate.sh run` 再重跑；不要为此改代码或放宽门禁。',
                  file=sys.stderr)
        return 1
    new_drift = r['gaps'].get('annotations_new_drift') or []
    if new_drift:
        print(f'[GATE] FAIL: OpenAPI 注解新增 {len(new_drift)} 个库里没有的权限码（文档漂移不能增长）：',
              file=sys.stderr)
        marks = git_worktree_marks()
        sources = r.get('annotation_sources') or {}
        for c in new_drift[:10]:
            print(f'  - {c}', file=sys.stderr)
            for src in (sources.get(c) or [])[:3]:
                mark = marks.get(src)
                where = f'（{mark}）' if mark else '（已提交，HEAD 内既有）'
                print(f'      ← {src}{where}', file=sys.stderr)
        print('  归因：带「未提交 / staged」标记的出处，说明这个码来自工作区里尚未落库的改动，'
              '先确认归属再决定改注解还是播种（不是自己改的就别动）。', file=sys.stderr)
        print('  处理：注解改成库里真码，或（确属新能力）补迁移 seed 权限；'
              '若确认是历史遗留可 --update-annotation-baseline 播种。', file=sys.stderr)
        return 1
    known = r['counts'].get('annotations_known_drift') or 0
    if known:
        print(f'[GATE] 提示: OpenAPI 注解另有 {known} 个已知文档漂移（基线登记，不阻断）', file=sys.stderr)
    scope = 'DB' if r['db_state'] == 'ok' else '迁移生成块（离线）'
    print(f'\n[GATE] PASS: 权限码三端一致（口径 {scope}）', file=sys.stderr)
    return 0


if __name__ == '__main__':
    if '--selftest' in sys.argv:
        sys.exit(selftest())
    sys.exit(main())
