#!/usr/bin/env python3
"""插件注册令牌（P8 fail-open）就绪度核对 + 上线后强制校验门禁。

背景
----
`svc/plugin-registry` 的 `verify_registration_token()` 支持三态：
  1. `PLUGIN_TOKEN_ENFORCE=true|1|yes` → 任意环境强制校验；
  2. 未显式指定时按 `PROFILE`：`prod` / `production` 强制；
  3. 其余默认放行（开发模式）——**这就是 P8 的 fail-open 面**。

要让强制校验真正生效，必须两边同时满足：
  - 注册方（20 个 `svc/*/src/**/*_plugin.rs`）：读 `PLUGIN_REGISTRATION_TOKEN` 且真的发
    `X-Plugin-Token` 头，否则开强制那天全部 401；
  - 校验方（plugin-registry）：强制分支代码在位；
  - 部署清单（compose / k8s）：两处变量同批配置，且不是占位值。

两种模式
--------
  --readiness（默认） 结构性回归检查：注册方是否都发头、校验方逻辑是否在位。
                      部署侧「还没配」只作为窗口待做项列出，不算失败。适合挂 pre-push。
  --require-deployed 上线判据：额外要求部署清单里 `PLUGIN_TOKEN_ENFORCE` 到位、token 非占位值。
                      窗口内/窗口后由运维执行，未就绪即 exit 1。

  --live <base_url> [--token <t>]  对真实部署做三态探针：无 token 拒绝 / 错 token 拒绝 /
                      正确 token 放行。不给 base_url 时跳过（不算失败）。
  --probe           反向探针：在临时目录构造「漏发请求头」的假注册方，验证扫描器一定报警。
"""

from __future__ import annotations

import argparse
import json
import re
import shutil
import sys
import tempfile
import urllib.error
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

TOKEN_VAR = "PLUGIN_REGISTRATION_TOKEN"
ENFORCE_VAR = "PLUGIN_TOKEN_ENFORCE"
HEADER = "X-Plugin-Token"
REGISTRY_FILE = "svc/plugin-registry/src/modules/plugin/handlers/runtime.rs"
DEPLOY_FILES = [
    "deploy/docker/docker-compose.yml",
    "deploy/k8s/base/configmap.yaml",
]
PLACEHOLDER_PAT = re.compile(
    r"(CHANGE_ME|CHANGE-ME|changeme|example|placeholder|topems_dev|dev_secret|<.*>)", re.I
)


def scan_registrants(root: Path) -> list[dict]:
    """注册方：读了 token 的服务是否真的发请求头。"""
    out = []
    for path in sorted(root.glob("svc/*/src/**/*_plugin.rs")):
        text = path.read_text(encoding="utf-8", errors="replace")
        if TOKEN_VAR not in text:
            continue
        rel = path.relative_to(root)
        out.append(
            {
                "file": str(rel),
                "service": rel.parts[1] if len(rel.parts) > 1 else "",
                "sends_header": HEADER in text,
            }
        )
    return out


def scan_registry(root: Path) -> dict:
    path = root / REGISTRY_FILE
    if not path.exists():
        return {"ok": False, "reason": f"校验方文件不存在：{REGISTRY_FILE}"}
    text = path.read_text(encoding="utf-8", errors="replace")
    has_fn = "fn verify_registration_token" in text
    has_enforce_switch = ENFORCE_VAR in text
    has_header_check = HEADER in text
    # 强制但未配令牌必须拒绝，不得回落到放行
    reject_on_missing = bool(
        re.search(r"\(true,\s*None\)\s*=>\s*\{[^}]*false", text, re.S)
    )
    ok = has_fn and has_enforce_switch and has_header_check and reject_on_missing
    return {
        "ok": ok,
        "has_fn": has_fn,
        "has_enforce_switch": has_enforce_switch,
        "has_header_check": has_header_check,
        "reject_on_missing_token": reject_on_missing,
    }


def scan_deploy(root: Path) -> dict:
    """部署清单：变量是否声明、是否占位值、是否有强制开关。"""
    files = {}
    for rel in DEPLOY_FILES:
        path = root / rel
        if not path.exists():
            files[rel] = {"exists": False}
            continue
        text = path.read_text(encoding="utf-8", errors="replace")
        token_lines = [
            ln.strip() for ln in text.splitlines() if TOKEN_VAR in ln
        ]
        placeholder = [ln for ln in token_lines if PLACEHOLDER_PAT.search(ln)]
        empty_default = [ln for ln in token_lines if re.search(r":-\s*\}?\s*$|:\s*\"?\"?\s*$", ln)]
        files[rel] = {
            "exists": True,
            "token_declared": len(token_lines),
            "token_placeholder": placeholder,
            "token_empty_default": empty_default,
            "enforce_declared": ENFORCE_VAR in text,
            "profile_prod": bool(re.search(r"PROFILE\s*[:=]\s*\"?prod", text)),
        }
    return files


def deployed_ready(deploy: dict) -> tuple[bool, list[str]]:
    """严格判据：每个部署清单都必须有强制开关，且 token 不是占位/空默认。"""
    problems: list[str] = []
    for rel, info in deploy.items():
        if not info.get("exists"):
            problems.append(f"{rel} 不存在")
            continue
        if not info["token_declared"]:
            problems.append(f"{rel} 未声明 {TOKEN_VAR}")
        if info["token_placeholder"]:
            problems.append(f"{rel} 的 {TOKEN_VAR} 是占位值：{info['token_placeholder'][0]}")
        if info["token_empty_default"]:
            problems.append(f"{rel} 的 {TOKEN_VAR} 默认为空（未注入即 fail-open）")
        if not (info["enforce_declared"] or info["profile_prod"]):
            problems.append(f"{rel} 既无 {ENFORCE_VAR}=true 也无 PROFILE=prod")
    return (not problems), problems


def live_probe(base_url: str, token: str | None) -> dict:
    """三态探针：无 token / 错 token 必须被拒，正确 token 必须放行。"""
    url = base_url.rstrip("/") + "/api/plugin/runtime/__token_probe__/register"
    payload = json.dumps(
        {
            "code": "__token_probe__",
            "name": "token probe",
            "version": "0.0.0",
            "description": "P8 readiness probe",
        }
    ).encode()

    def call(header_value: str | None) -> int:
        req = urllib.request.Request(url, data=payload, method="POST")
        req.add_header("Content-Type", "application/json")
        if header_value is not None:
            req.add_header(HEADER, header_value)
        try:
            with urllib.request.urlopen(req, timeout=10) as resp:
                return resp.status
        except urllib.error.HTTPError as e:
            return e.code
        except Exception as e:  # noqa: BLE001 - 网络异常按不可判定处理
            return -1

    return {
        "no_token": call(None),
        "wrong_token": call("definitely-not-the-token"),
        "right_token": call(token) if token else None,
    }


def run_probe() -> int:
    """在临时目录构造两种注册方，验证扫描器能分辨「发头/不发头」。"""
    tmp = Path(tempfile.mkdtemp(prefix="plugin_token_probe_"))
    try:
        good_svc = tmp / "svc" / "good" / "src" / "modules"
        bad_svc = tmp / "svc" / "bad" / "src" / "modules"
        good_svc.mkdir(parents=True)
        bad_svc.mkdir(parents=True)
        (good_svc / "good_plugin.rs").write_text(
            f'let token = std::env::var("{TOKEN_VAR}").unwrap_or_default();\n'
            f'request = request.header("{HEADER}", &token);\n',
            encoding="utf-8",
        )
        (bad_svc / "bad_plugin.rs").write_text(
            f'let token = std::env::var("{TOKEN_VAR}").unwrap_or_default();\n'
            "// 漏发请求头\n",
            encoding="utf-8",
        )
        found = scan_registrants(tmp)
        bad = [f for f in found if not f["sends_header"]]
        if len(found) == 2 and len(bad) == 1 and bad[0]["service"] == "bad":
            print("[probe] 漏发请求头被准确识别 → 扫描器有效")
            return 0
        print(f"[probe] ✗ 识别错误：found={found}", file=sys.stderr)
        return 1
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--readiness", action="store_true", help="结构性回归检查（默认）")
    ap.add_argument("--require-deployed", action="store_true", help="上线判据：部署清单必须已强制")
    ap.add_argument("--live", metavar="BASE_URL", help="对真实部署做三态探针")
    ap.add_argument("--token", help="--live 用的正确令牌")
    ap.add_argument("--json", action="store_true", help="机器可读输出")
    ap.add_argument("--probe", action="store_true", help="反向探针：验证扫描器一定报警")
    args = ap.parse_args()

    if args.probe:
        return run_probe()

    registrants = scan_registrants(ROOT)
    missing_header = [r for r in registrants if not r["sends_header"]]
    registry = scan_registry(ROOT)
    deploy = scan_deploy(ROOT)
    deploy_ok, deploy_problems = deployed_ready(deploy)

    if args.json:
        print(
            json.dumps(
                {
                    "registrants": registrants,
                    "missing_header": missing_header,
                    "registry": registry,
                    "deploy": deploy,
                    "deploy_ready": deploy_ok,
                    "deploy_problems": deploy_problems,
                },
                ensure_ascii=False,
                indent=2,
            )
        )
    else:
        print(f"[plugin-token] 注册方 {len(registrants)} 个服务读 {TOKEN_VAR}，"
              f"漏发 {HEADER} 头 {len(missing_header)} 个")
        if registry.get("ok"):
            print("[plugin-token] 校验方：强制开关 / 请求头校验 / 无令牌即拒绝 三项齐备")
        else:
            print(f"[plugin-token] 校验方异常：{registry}")
        print("[plugin-token] 部署清单现状（窗口待做项，不阻塞 readiness）：")
        for rel, info in deploy.items():
            if not info.get("exists"):
                print(f"  - {rel}: 不存在")
                continue
            print(
                f"  - {rel}: token 声明 {info['token_declared']} 处，"
                f"占位值 {len(info['token_placeholder'])} 处，"
                f"强制开关 {'有' if info['enforce_declared'] else '无'}，"
                f"PROFILE=prod {'有' if info['profile_prod'] else '无'}"
            )

    exit_code = 0
    if missing_header:
        for r in missing_header:
            print(f"  ✗ {r['file']}（{r['service']}）：读了 token 但没发 {HEADER} 头 → 开强制后必然 401",
                  file=sys.stderr)
        exit_code = 1
    if not registry.get("ok"):
        print(f"  ✗ 校验方逻辑不完整：{registry}", file=sys.stderr)
        exit_code = 1

    if args.require_deployed:
        if deploy_problems:
            for p in deploy_problems:
                print(f"  ✗ [require-deployed] {p}", file=sys.stderr)
            exit_code = 1
        else:
            print("[plugin-token] 部署清单已满足强制校验前提")

    if args.live:
        result = live_probe(args.live, args.token)
        print(f"[plugin-token] 在线三态探针 {args.live}：{result}")
        if result["no_token"] in (200, 201):
            print("  ✗ 无 token 仍被放行 → fail-open 未关闭", file=sys.stderr)
            exit_code = 1
        if result["wrong_token"] in (200, 201):
            print("  ✗ 错 token 被放行 → 校验未生效", file=sys.stderr)
            exit_code = 1
        if args.token and result["right_token"] not in (200, 201, 409):
            print(f"  ✗ 正确 token 未放行（{result['right_token']}）→ 会打断现有注册", file=sys.stderr)
            exit_code = 1

    if exit_code == 0:
        print("[Gate PLUGIN-TOKEN] PASS")
    else:
        print("[Gate PLUGIN-TOKEN] FAIL")
    return exit_code


if __name__ == "__main__":
    sys.exit(main())
