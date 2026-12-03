# P8 插件注册 fail-open 关闭窗口操作单（2026-12-01）

> 编号：**P8 / CORE-05** ｜ 出具：研发侧 ｜ 状态：**技术侧就绪，窗口未执行**
> 核对工具：`scripts/audit-plugin-token-enforce.py`（`--readiness` / `--require-deployed` / `--live` / `--probe`）
> 登记处：`docs/audit/2026-11/遗留问题总清单-2026-11-30.md` §8 的 P8 行

---

## 一、为什么现在不能直接把默认值改掉

`svc/plugin-registry/src/modules/plugin/handlers/runtime.rs` 的 `verify_registration_token()` 是三态：

| 条件 | 行为 | 说明 |
| --- | --- | --- |
| `PLUGIN_TOKEN_ENFORCE=true/1/yes` | 强制校验 | 无 token 或错 token 一律拒绝 |
| 未设 ENFORCE 且 `PROFILE=prod/production` | 强制校验 | 同上 |
| 其余（dev / staging / 未设） | **放行** | 这就是 fail-open 面 |

注册是**服务启动期的一次性调用**：20 个服务各自带 `X-Plugin-Token` 打 `/api/plugin/runtime/<code>/register`。如果先把校验方改成 fail-closed，而任一注册方还没拿到同一枚 token，那次注册直接 401，该服务的插件在门户里就消失（导航、权限、模块清单一起掉）。所以顺序只能是「先让两边都拿到 token（此时仍不强制）→ 确认能通 → 再开强制」。

---

## 二、现状实测（2026-12-01，`--readiness`）

```
注册方 20 个服务读 PLUGIN_REGISTRATION_TOKEN，漏发 X-Plugin-Token 头 0 个
校验方：强制开关 / 请求头校验 / 无令牌即拒绝 三项齐备
部署清单现状：
  - deploy/docker/docker-compose.yml: token 声明 2 处，占位值 0 处，强制开关 无，PROFILE=prod 无
  - deploy/k8s/base/configmap.yaml: token 声明 1 处，占位值 1 处，强制开关 无，PROFILE=prod 无
[Gate PLUGIN-TOKEN] PASS（readiness）
```

读法：

- **好消息**：20 个注册方全部已经会发请求头——「开强制那天全 401」的风险不在代码，纯在配置注入。这是本次核对最有价值的结论。
- **待办**：两份部署清单都没有强制开关；compose 的 token 默认空（不注入即自动 fail-open），k8s 的是占位值 `CHANGE_ME_...`。所以 `--require-deployed` 现在是预期的 **FAIL**。

---

## 三、窗口步骤（编号执行，每步都有验证）

### 步骤 1：生成并分发同一枚 token

```bash
openssl rand -hex 32        # 记为 $PLUGIN_TOKEN，只在这一批窗口内使用
```

投放到 secret 管理（k8s Secret / 主机 env 文件），**不要**写进仓库任何文件。

### 步骤 2：给注册方与校验方同时注入（不加强制开关）

compose（`deploy/docker/docker-compose.yml`，两处：`x-common-env` 与 `qms` 的 environment）：

```yaml
      - PLUGIN_REGISTRATION_TOKEN=${PLUGIN_REGISTRATION_TOKEN:?must be set}
      # 本步先不动 ENFORCE；缺值时 compose 启动即报错，避免空 token 悄悄放行
```

k8s（`deploy/k8s/base/configmap.yaml` 的占位值改引用 Secret）：

```yaml
  PLUGIN_REGISTRATION_TOKEN: ""   # 改由 Deployment 注入，见下
# Deployment env：
#   - name: PLUGIN_REGISTRATION_TOKEN
#     valueFrom: { secretKeyRef: { name: topems-secrets, key: plugin-registration-token } }
```

> **部署边界（2026-12-04 勘查）**：本仓 `deploy/k8s/base/` 仅中间件（postgres/rabbitmq/redis）+ configmap，**业务 Deployment 不在本仓**——上面的 `secretKeyRef` 由部署编排侧的业务工作负载挂载，不在此仓库改。systemd 形态下 29 个业务单元走主机 `EnvironmentFile=/opt/topems/config/*.env`（grafana / prometheus 监控单元除外），token / `PLUGIN_TOKEN_ENFORCE` / `PROFILE` 写在主机 env 文件，不进仓库。探针 `--readiness` / `--require-deployed` 仓内静态只覆盖 compose 与 k8s configmap 两处。

验证：`--require-deployed` 此时仍会因「无强制开关」失败，但**占位值与空默认两项应当消失**。

### 步骤 3：滚动重启（先 registry，后 20 个注册方）

注册只在启动时发生，所以必须重启注册方；只重启 registry 不会触发重新注册。

### 步骤 4：确认「带 token 能通」（此时强制还没开）

```bash
python3 scripts/audit-plugin-token-enforce.py --live http://<registry-host>:<port> --token "$PLUGIN_TOKEN"
# 期望：right_token ∈ {200, 201, 409}（409=已存在，同样算通）
# 期望：no_token / wrong_token 此时仍是 2xx —— 因为强制还没开，这不算失败
```

同时看 registry 日志：不应出现 `Registration denied`。门户侧应能看到全部 20 个插件在线。

### 步骤 5：打开强制开关

compose：

```yaml
      - PLUGIN_TOKEN_ENFORCE=${PLUGIN_TOKEN_ENFORCE:-true}
```

k8s：

```yaml
  PLUGIN_TOKEN_ENFORCE: "true"
```

只重启 **plugin-registry**（注册方不需要重启）。

### 步骤 6：三态探针验收（这一步才判定 fail-open 是否关闭）

```bash
python3 scripts/audit-plugin-token-enforce.py --require-deployed \
  --live http://<registry-host>:<port> --token "$PLUGIN_TOKEN"
```

期望：

| 探针 | 期望 | 含义 |
| --- | --- | --- |
| 无 token | 401 / 403 | fail-open 已关闭 |
| 错 token | 401 / 403 | 校验真的在比对，不是只看头存在 |
| 正确 token | 200 / 201 / 409 | 没有把正常注册一起打死 |

任一不符即 FAIL（脚本 exit 1）。再补一次**真实业务验证**：随便重启一个业务服务（例如 wms），确认它的插件仍能注册成功、门户导航正常。

### 步骤 7：收口登记

`--require-deployed` 绿 + 三态吻合 + 20 插件在线 → 在遗留清单 §8 的 P8 行记录窗口日期、执行人、token 轮换周期，该行改为 ✅。

---

## 四、回滚（三种情形，都只影响注册，不影响业务读写）

| 情形 | 动作 | 生效方式 |
| --- | --- | --- |
| 开强制后发现某服务注册被拒 | `PLUGIN_TOKEN_ENFORCE=false` → 重启 registry | 立即恢复 fail-open，业务无感 |
| token 注入错了（值不一致） | 统一改为正确值 → 重启 registry + 相关注册方 | 注册重试即可，无需回滚代码 |
| 需要完整回退 | 回滚 compose/k8s 变更 → 重启 | 回到「有 token 但不强制」的现状 |

注册失败的表象是「该服务插件消失」，不会导致该服务自身 API 不可用——这是这次窗口风险可控的根本原因。

---

## 五、明确没做的事（避免被当成已解决）

1. **默认值没改**：`verify_registration_token()` 仍是「未设 ENFORCE 且非 prod 就放行」。改成默认 fail-closed 会让现网所有未注入 token 的部署在升级瞬间全部 401，必须等窗口做完、且所有环境都注入 token 之后，才能单独提一次「默认 fail-closed」的变更。
2. **compose / k8s 文件没改**：上面第二、五步的片段是**待窗口执行**的方案，不是已合入的配置。
3. **窗口未执行**：本文档只把「配置核对 + 顺序 + 判据 + 回滚」准备好，实际切换需要运维窗口。

---

## 六、复跑与反证

```bash
python3 scripts/audit-plugin-token-enforce.py                    # readiness（挂 pre-push 第 52 条）
python3 scripts/audit-plugin-token-enforce.py --require-deployed # 窗口判据（现在应为 FAIL）
python3 scripts/audit-plugin-token-enforce.py --probe            # 反向探针：构造漏发请求头的假注册方
python3 scripts/audit-plugin-token-enforce.py --json | jq .      # 机器可读，便于工单留证
```

`--probe` 在临时目录造一好一坏两个注册方，断言「坏的那个一定被标出来」——防止扫描器退化成永远 PASS。
