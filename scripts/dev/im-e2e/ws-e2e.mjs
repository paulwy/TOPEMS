#!/usr/bin/env node
/**
 * IM 实时通道端到端联调（本机 scratch 栈，communication:8084 + unified-core:8000）。
 *
 * 覆盖断言：
 *   1. 双通道收发：A/B 订阅同一房间，A REST 发消息，B 收到 op=sent 的 im_message 帧；
 *      出站 payload 白名单不透传 tenant_id / reader_id。
 *   2. 非成员拒订：C（不在成员表）订阅同一房间，收到 4003 not a room member。
 *   3. 已读回执同步：A 标记整室已读，B 收到 op=read 帧（reader_id 不透传）。
 *   4. 断线重连补偿：B 断开重连并重订后，REST 拉历史基线可补发此前消息。
 *
 * 前置：`start-im-e2e.sh up` 已起栈；`issue-tokens.py` 已生成 im-e2e.tokens.json。
 * 签名：HMAC-SHA256(hex)，key=.env JWT_SECRET；原文=去掉 signature 后的紧凑 JSON
 * （与 unified-core ws.rs 验签口径一致）。
 */
import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const HERE = path.dirname(fileURLToPath(import.meta.url));
const ROOT = path.resolve(HERE, '..', '..', '..');

const CORE_WS = process.env.CORE_WS_URL || 'ws://localhost:8000/ws/core/im';
const COMM = process.env.COMM_URL || 'http://localhost:8084/api/communication';
const WS_TIMEOUT = 6000;

// ---- 载入 .env JWT_SECRET（与服务进程同一密钥，仅用于本地 HMAC 签名，不回显）----
function loadEnv() {
  const env = {};
  const file = path.join(ROOT, '.env');
  if (fs.existsSync(file)) {
    for (const line of fs.readFileSync(file, 'utf8').split('\n')) {
      const t = line.trim();
      if (!t || t.startsWith('#') || !t.includes('=')) continue;
      const [k, ...rest] = t.split('=');
      env[k.trim()] = rest.join('=').trim().replace(/^["']|["']$/g, '');
    }
  }
  return env;
}

const env = loadEnv();
const SECRET = process.env.JWT_SECRET || env.JWT_SECRET || '';
if (SECRET.length < 32) {
  console.error('✗ JWT_SECRET 缺失或不足 32 位');
  process.exit(2);
}

const tokens = JSON.parse(fs.readFileSync(path.join(HERE, 'im-e2e.tokens.json'), 'utf8'));
const TENANT = tokens.tenant;
const ROOM = tokens.room;
const CHANNEL = `im:room:${ROOM}`;
const U = tokens.users;

// ---- 断言收集 ----
const results = [];
function check(name, ok, detail = '') {
  results.push({ name, ok, detail });
  console.log(`${ok ? '✓ PASS' : '✗ FAIL'}  ${name}${detail ? ` — ${detail}` : ''}`);
}
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// ---- REST ----
async function rest(method, relPath, token, body) {
  const headers = {
    Authorization: `Bearer ${token}`,
    'X-Tenant-ID': TENANT,
    'Content-Type': 'application/json',
  };
  const res = await fetch(`${COMM}${relPath}`, {
    method,
    headers,
    body: body ? JSON.stringify(body) : undefined,
  });
  const json = await res.json().catch(() => ({}));
  return { status: res.status, json };
}

// ---- WS ----
function hmacHex(message) {
  return crypto.createHmac('sha256', SECRET).update(message).digest('hex');
}

/**
 * 服务端验签原文 = `serde_json::to_string(去掉 signature 的帧)`。
 * 后端 serde_json 未启用 preserve_order，对象键按字母序重排；故签名原文必须
 * 用按键排序的紧凑 JSON 构造，与服务端重序列化结果逐字节一致。
 */
function stableStringify(v) {
  if (v === null || typeof v !== 'object') return JSON.stringify(v);
  if (Array.isArray(v)) return `[${v.map(stableStringify).join(',')}]`;
  const keys = Object.keys(v).sort();
  return `{${keys.map((k) => `${JSON.stringify(k)}:${stableStringify(v[k])}`).join(',')}}`;
}

function openWs(label, token) {
  return new Promise((resolve, reject) => {
    const url = `${CORE_WS}?token=${encodeURIComponent(token)}&tenant_id=${TENANT}`;
    const ws = new WebSocket(url);
    const box = { label, ws, inbox: [], waiters: [] };
    const timer = setTimeout(() => reject(new Error(`${label} WS 连接超时`)), WS_TIMEOUT);

    ws.addEventListener('open', () => {
      ws.addEventListener('message', (ev) => {
        let parsed;
        try {
          parsed = JSON.parse(ev.data);
        } catch {
          return;
        }
        box.inbox.push(parsed);
        const idx = box.waiters.findIndex((w) => w.pred(parsed));
        if (idx >= 0) {
          const [w] = box.waiters.splice(idx, 1);
          w.resolve(parsed);
        }
      });
      ws.addEventListener('close', () => {
        for (const w of box.waiters.splice(0)) w.reject(new Error(`${label} 连接已关闭`));
      });
      ws.addEventListener('error', (ev) => {
        reject(new Error(`${label} WS 错误: ${ev.message || ev.type}`));
      });
    });

    ws.addEventListener('open', () => {
      clearTimeout(timer);
      waitFrame(box, (f) => f.type === 'auth_success', WS_TIMEOUT)
        .then((frame) => {
          check(`${label} 握手鉴权`, frame.payload?.user_id != null, `user=${frame.payload?.user_id}`);
          resolve(box);
        })
        .catch(reject);
    });
  });
}

function waitFrame(box, pred, timeout = WS_TIMEOUT) {
  return new Promise((resolve, reject) => {
    const hit = box.inbox.find(pred);
    if (hit) return resolve(hit);
    const timer = setTimeout(() => reject(new Error(`${box.label} 等待帧超时`)), timeout);
    box.waiters.push({
      pred,
      resolve: (f) => {
        clearTimeout(timer);
        resolve(f);
      },
      reject: (e) => {
        clearTimeout(timer);
        reject(e);
      },
    });
  });
}

function signedSend(box, frame) {
  const plain = stableStringify(frame);
  const signature = hmacHex(plain);
  const out = { ...frame, signature };
  box.ws.send(JSON.stringify(out));
}

function subscribe(box, channel) {
  const frame = { jsonrpc: '2.0', id: crypto.randomUUID(), method: 'subscribe', params: { channel } };
  signedSend(box, frame);
  return waitFrame(box, (f) => f.id === frame.id);
}

// ---- 主流程 ----
async function main() {
  console.log(`\n[im-e2e] 房间=${ROOM} 租户=${TENANT}\n`);

  // 1) B 先订阅在线，A 再订阅
  const B = await openWs('B', U.B.token);
  const bSubB = await subscribe(B, CHANNEL);
  check('B 订阅房间成功', bSubB.result?.status === 'subscribed', JSON.stringify(bSubB.result || bSubB.error));

  const A = await openWs('A', U.A.token);
  const bSubA = await subscribe(A, CHANNEL);
  check('A 订阅房间成功', bSubA.result?.status === 'subscribed', JSON.stringify(bSubA.result || bSubA.error));

  // 2) 非成员 C 拒订
  const C = await openWs('C', U.C.token);
  const cSub = await subscribe(C, CHANNEL);
  check('C 非成员被拒订 4003', cSub.error?.code === 4003, `code=${cSub.error?.code} msg=${cSub.error?.message}`);

  // 3) 双通道收发：A 发消息 → B 收到 sent 帧
  const stamp = crypto.randomBytes(4).toString('hex');
  const content = `e2e sent ${stamp}`;
  const send = await rest('POST', `/im/rooms/${ROOM}/messages`, U.A.token, { content, type: 'text' });
  check('A REST 发消息 200', send.status === 200 && send.json.success === true, `id=${send.json.data?.id}`);

  const sentFrame = await waitFrame(
    B,
    (f) => f.type === 'im_message' && f.payload?.op === 'sent' && f.payload?.content === content,
  );
  const p = sentFrame.payload || {};
  check('B 收到 op=sent 帧', p.op === 'sent' && p.room_id === ROOM && p.sender_id === U.A.id,
    `id=${p.id} sender=${p.sender_name} type=${p.message_type}`);
  check('出站帧不透传 tenant_id', p.tenant_id === undefined);
  check('出站帧不透传 reader_id', p.reader_id === undefined);
  check('sent 帧携带消息 id', typeof p.id === 'string' && p.id.length > 0);

  // 4) 已读回执：A 已读 → B 收到 read 帧
  const read = await rest('POST', `/im/rooms/${ROOM}/read`, U.A.token);
  check('A REST 标记已读 200', read.status === 200 && read.json.success === true);

  const readFrame = await waitFrame(
    B,
    (f) => f.type === 'im_message' && f.payload?.op === 'read' && f.payload?.room_id === ROOM,
  );
  const rp = readFrame.payload || {};
  check('B 收到 op=read 回执帧', rp.op === 'read' && rp.room_id === ROOM, `message_id=${rp.id}`);
  check('read 帧不透传 reader_id', rp.reader_id === undefined);

  // 5) 断线重连补偿：B 断开重连、重订，REST 拉基线补发历史
  B.ws.close();
  await sleep(500);
  const B2 = await openWs('B(重连)', U.B.token);
  const bReSub = await subscribe(B2, CHANNEL);
  check('B 重连后重订成功', bReSub.result?.status === 'subscribed', JSON.stringify(bReSub.result || bReSub.error));

  const hist = await rest('GET', `/im/rooms/${ROOM}/messages?limit=50&offset=0`, U.B.token);
  const items = hist.json.data?.items || hist.json.data?.messages || [];
  const found = items.find((m) => m.content === content);
  check('重连后 REST 基线补发历史消息', hist.status === 200 && !!found, `total=${hist.json.data?.total} 命中=${!!found}`);

  // 清理
  for (const box of [A, B2, C]) {
    try { box.ws.close(); } catch { /* noop */ }
  }

  // 汇总
  const failed = results.filter((r) => !r.ok);
  console.log(`\n[im-e2e] 合计 ${results.length} 项，通过 ${results.length - failed.length}，失败 ${failed.length}\n`);
  process.exit(failed.length ? 1 : 0);
}

main().catch((e) => {
  console.error('✗ 联调异常:', e.message);
  process.exit(2);
});
