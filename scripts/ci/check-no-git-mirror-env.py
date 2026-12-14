#!/usr/bin/env python3
"""禁止 workflow/action 把 git 的地址改写到镜像站（只读校验，命中即退出 1）。

背景（2026-12-11）：`github.com` 不通之后，仓库这边一直在 workflow 的 env 里塞
`GIT_CONFIG_COUNT` / `GIT_CONFIG_KEY_0` / `GIT_CONFIG_VALUE_0`，用 `url.<mirror>.insteadOf`
把 `https://github.com/` 重写成镜像站。这条路三次翻车：

- `ghfast.top` 全节点 TCP 不通 → 每个 job 死在 `actions/checkout` 的 133s 超时（#1426）；
- 换成 `ghproxy.net` 后单次 `ls-remote` 27s、clone 更慢，仍不可用；
- 镜像域一换，宿主 shim 里「按域名剥离」的规则当场失效，只能再改一次 shim。

口径：**镜像/代理属于宿主环境（局域网只读镜像 + CONNECT 代理兜底），不属于共享 workflow**。
一处镜像写进 workflow，等于所有宿主的所有 job 共用同一个可能挂掉的单点。

判据（结构性，不认域名）：
R1 出现任何 `GIT_CONFIG_*` 注入（`COUNT` / `PARAMETERS` / `GLOBAL` / `SYSTEM` /
   `KEY_<n>` / `VALUE_<n>`）即违规——不认大小写、不认带引号的 YAML 键名、不认内联
   flow mapping，也不放行「`VALUE` 被单删、只留 `COUNT` + `KEY`」的半残形态（git 2.56
   下 `fatal: unable to parse command-line config`，exit 128，任何 git 命令都死）。
R2 出现 `url.<scheme>://<host>/….insteadOf` 且 host 不是 github 系即违规。key 按结构
   取 host，`.insteadOf` 大小写不限，不再列镜像域名。

注释行（`#` 开头）不参与判定，允许文字里提到这些变量名。

用法：
  python3 scripts/ci/check-no-git-mirror-env.py            # 扫全仓 .github/
  python3 scripts/ci/check-no-git-mirror-env.py --changed-only
  python3 scripts/ci/check-no-git-mirror-env.py --selftest
"""
import glob
import re
import subprocess
import sys

SCAN_GLOBS = ('.github/workflows/*.yml', '.github/workflows/*.yaml',
              '.github/actions/*/action.yml', '.github/actions/*/action.yaml')

GIT_CONFIG_INJECT = re.compile(
    r'GIT_CONFIG_(?:COUNT|PARAMETERS|GLOBAL|SYSTEM|KEY_\d+|VALUE_\d+)', re.IGNORECASE)

INSTEADOF = re.compile(r'url\.(?P<scheme>[a-z+]+)://(?P<authority>[^/\s"\']+)',
                       re.IGNORECASE)
ALLOWED_HOSTS = ('github.com', 'api.github.com', 'codeload.github.com',
                 'raw.githubusercontent.com')


def _host_of(authority):
    """把 `git@host:port` / `host:port` / `[::1]:22` 收敛成 host。"""
    host = authority.rsplit('@', 1)[-1]
    if host.startswith('['):
        return host.split(']', 1)[0].lstrip('[')
    return host.split(':', 1)[0]


def scan_line(line):
    """单行判定，返回原因或空串。注释行直接放行。"""
    stripped = line.strip()
    if not stripped or stripped.startswith('#'):
        return ''
    m = GIT_CONFIG_INJECT.search(line)
    if m:
        return f'workflow 里注入 git config（{m.group(0)}）'
    if 'insteadof' in line.lower():
        for hit in INSTEADOF.finditer(line):
            host = _host_of(hit.group('authority'))
            if host.lower() not in ALLOWED_HOSTS:
                return f'insteadOf 把 git 地址指向非 github host（{host}）'
    return ''


def scan_file(path, read=None, exists=None):
    """扫描单个文件，返回 [(lineno, reason)]。selftest 用注入的 read/exists。"""
    if exists is not None and not exists(path):
        return []
    text = read(path) if read else open(path, encoding='utf-8').read()
    bad = []
    for idx, line in enumerate(text.split('\n'), 1):
        why = scan_line(line)
        if why:
            bad.append((idx, why))
    return bad


def targets(changed_only):
    if not changed_only:
        return sorted({f for g in SCAN_GLOBS for f in glob.glob(g)})
    try:
        diff = subprocess.run(['git', 'diff', '--cached', '--name-only', '--diff-filter=ACMR'],
                              capture_output=True, text=True, check=True).stdout
        diff += subprocess.run(['git', 'diff', '--name-only', '--diff-filter=ACMR'],
                               capture_output=True, text=True, check=True).stdout
    except Exception:
        diff = ''
    files = {l.strip() for l in diff.splitlines() if l.strip()}
    return sorted(f for f in files if f.startswith('.github/') and f.endswith(('.yml', '.yaml')))


def selftest():
    cases = [
        ('镜像注入必被拦（ghproxy）',
         '      GIT_CONFIG_KEY_0: url.https://ghproxy.net/https://github.com/.insteadOf\n', 1),
        ('同形态换域名必被拦（ghfast）',
         '      GIT_CONFIG_KEY_0: url.https://ghfast.top/https://github.com/.insteadOf\n', 1),
        ('自建内网镜像必被拦（git://）',
         '      GIT_CONFIG_KEY_0: url.git://192.168.110.61/TOPEMS.git.insteadOf\n', 1),
        ('canonical 也是注入，同样拦',
         '      GIT_CONFIG_KEY_0: url.https://github.com/https://github.com/.insteadOf\n', 1),
        ('run: 里手写 insteadOf 也拦',
         '        run: git config --global url.https://ghproxy.net/https://github.com/.insteadOf\n', 1),
        ('带引号的 YAML 键名也拦',
         '      "GIT_CONFIG_KEY_0": url.https://ghproxy.net/https://github.com/.insteadOf\n', 1),
        ('小写 .insteadof 也拦',
         '        run: git config --global url.https://ghfast.top/https://github.com/.insteadof\n', 1),
        ('半残形态（COUNT+KEY 缺 VALUE）逐行拦',
         '      GIT_CONFIG_COUNT: "1"\n      GIT_CONFIG_KEY_0: url.https://ghproxy.net/https://github.com/.insteadOf\n', 2),
        ('内联 flow mapping 也拦',
         '    env: {GIT_CONFIG_COUNT: "1", GIT_CONFIG_KEY_0: url.https://ghfast.top/https://github.com/.insteadOf}\n', 1),
        ('纯注释提及不拦',
         '      # 历史：这里曾有 GIT_CONFIG_COUNT / GIT_CONFIG_KEY_0 注入，已下线\n', 0),
        ('普通 env 不拦',
         '      NODE_OPTIONS: --max-old-space-size=4096\n', 0),
        ('ssh 指向 github 不拦',
         '        run: git config --global url.ssh://git@github.com/.insteadOf\n', 0),
    ]
    ok = True
    for name, text, want in cases:
        got = len(scan_file('x.yml', read=lambda _p, t=text: t, exists=lambda _p: True))
        flag = 'PASS' if got == want else 'FAIL'
        if got != want:
            ok = False
        print(f'  [{flag}] {name}: 命中 {got}，期望 {want}')
    print('selftest: ' + ('OK' if ok else 'FAILED'))
    return 0 if ok else 1


def main():
    if '--selftest' in sys.argv:
        return selftest()
    files = targets('--changed-only' in sys.argv)
    total = 0
    for f in files:
        for lineno, why in scan_file(f):
            print(f'{f}:{lineno}: {why}')
            total += 1
    if total:
        print(f'\nFAIL: {total} 处 workflow 仍在注入 git 镜像地址。')
        print('镜像/代理属宿主环境：仓内只保留 canonical https://github.com/，')
        print('宿主侧由 git shim 统一处理（局域网只读镜像 + CONNECT 代理兜底）。')
        return 1
    print(f'OK: 扫描 {len(files)} 个 workflow/action 文件，未发现 git 镜像注入。')
    return 0


if __name__ == '__main__':
    sys.exit(main())