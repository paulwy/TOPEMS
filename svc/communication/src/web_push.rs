//! Web Push 端到端：VAPID（RFC 8292）+ 载荷加密（RFC 8291 / RFC 8188）+ 投递。
//!
//! # 为什么自己实现，不引 crate
//! 2026-12-04 实测 crates.io 直连返回 403（内网出口受限），`web-push` 类 crate 无法拉取；
//! 而 RFC 8291 Appendix A 给出了完整中间值与最终密文，可做**字节级**对照，因此自行实现
//! 并用官方测试向量验收，比"引一个装不上的依赖"更可证。
//!
//! # 分层
//! - 纯函数层：`generate_vapid_keys` / `vapid_authorization` / `encrypt_web_push*`
//!   —— 无 I/O，可被单测逐字节验证；
//! - 投递层：`send_web_push` —— 只负责 HTTP 头与状态码语义（404/410 = 订阅失效）；
//! - HTTP 层：`pub async fn ...` 若干 handler —— 只做鉴权、RLS 事务与 JSON 封装。

use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Extension, Json,
};
use base64::Engine as _;
use hmac::{Hmac, KeyInit, Mac};
use openssl::bn::{BigNum, BigNumContext};
use openssl::derive::Deriver;
use openssl::ec::{EcGroup, EcKey, EcPoint, PointConversionForm};
use openssl::ecdsa::EcdsaSig;
use openssl::hash::MessageDigest;
use openssl::nid::Nid;
use openssl::pkey::{PKey, Private, Public};
use openssl::sign::{Signer as EcSigner, Verifier as EcVerifier};
use serde::Deserialize;
use serde_json::json;
use sha2::Sha256;
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_db::scope::Db;
use uuid::Uuid;

type HmacSha256 = Hmac<Sha256>;

const B64: base64::engine::general_purpose::GeneralPurpose =
    base64::engine::general_purpose::URL_SAFE_NO_PAD;

/// 单条记录的明文字节上限（RFC 8188 rs=4096，减去 16 字节 tag 与 1 字节分隔符）。
const MAX_PAYLOAD: usize = 4079;
const RECORD_SIZE: u32 = 4096;
const VAPID_TTL_SECS: i64 = 12 * 60 * 60;

// ===== 纯函数：VAPID =====

/// 生成一对 VAPID 密钥，返回 `(private_b64url, public_b64url)`。
/// 私钥为 32 字节标量；公钥为未压缩点（65 字节，0x04 开头）——浏览器
/// `applicationServerKey` 接受的就是这个形态。
pub fn generate_vapid_keys() -> Result<(String, String), String> {
    let group = p256_group()?;
    let key = EcKey::generate(&group).map_err(|e| format!("生成 P-256 私钥失败: {e}"))?;
    let public = p256_public_from_key(&key, &group)?;
    // `EcKey::private_key().to_vec()` 是大端去前导零字节串：随机标量高位为 0 时短于 32
    // 字节（约 1/256 概率首字节为 0）。这里必须左补齐到定长 32，否则解码重建走
    // `p256_private_from_raw` 会被长度校验拒收，表现为偶发 flaky（#2035）。
    // 与 `ecdsa_der_to_raw` 对签名 r/s 的补零对齐，导出/重建两侧同一定长契约。
    let priv_raw = key.private_key().to_vec();
    if priv_raw.is_empty() || priv_raw.len() > 32 {
        return Err("P-256 私钥导出长度非法".into());
    }
    let mut priv32 = [0u8; 32];
    priv32[32 - priv_raw.len()..].copy_from_slice(&priv_raw);
    Ok((B64.encode(priv32), B64.encode(public)))
}

fn p256_group() -> Result<EcGroup, String> {
    EcGroup::from_curve_name(Nid::X9_62_PRIME256V1).map_err(|e| format!("加载 P-256 曲线失败: {e}"))
}

fn p256_public_from_key(
    key: &EcKey<Private>,
    group: &openssl::ec::EcGroupRef,
) -> Result<Vec<u8>, String> {
    let mut ctx = BigNumContext::new().map_err(|e| format!("初始化大数上下文失败: {e}"))?;
    key.public_key()
        .to_bytes(group, PointConversionForm::UNCOMPRESSED, &mut ctx)
        .map_err(|e| format!("导出 P-256 公钥失败: {e}"))
}

/// 由 32 字节标量重建私钥（公钥由标量乘基点导出）。
/// 之所以不直接 `EVP_PKEY_new_raw_private_key`：OpenSSL 对 EC 不提供裸私钥导入，
/// 必须走 EC_KEY 组件构造。私钥只来自本服务的库内存储或 RFC 测试向量。
fn p256_private_from_raw(raw: &[u8]) -> Result<PKey<Private>, String> {
    // 接受 1..=32 字节：兼容历史/外部落库的去前导零短标量，左补齐到定长 32 再构造。
    // 新生成的私钥经 `generate_vapid_keys` 已是 32 字节；此兜底防止既有短标量落库后重建失败。
    if raw.is_empty() || raw.len() > 32 {
        return Err("P-256 私钥必须是 1..=32 字节标量".into());
    }
    let mut padded = [0u8; 32];
    padded[32 - raw.len()..].copy_from_slice(raw);
    let raw = padded.as_slice();
    let group = p256_group()?;
    let private = BigNum::from_slice(raw).map_err(|e| format!("私钥标量非法: {e}"))?;
    let mut ctx = BigNumContext::new().map_err(|e| format!("初始化大数上下文失败: {e}"))?;
    let mut public = EcPoint::new(&group).map_err(|e| format!("初始化 P-256 点失败: {e}"))?;
    public
        .mul_generator2(&group, &private, &mut ctx)
        .map_err(|e| format!("推导 P-256 公钥失败: {e}"))?;
    let key = EcKey::from_private_components(&group, &private, &public)
        .map_err(|e| format!("构造 P-256 私钥失败: {e}"))?;
    key.check_key()
        .map_err(|e| format!("P-256 私钥自检失败: {e}"))?;
    PKey::from_ec_key(key).map_err(|e| format!("封装 P-256 私钥失败: {e}"))
}

fn p256_public_of(key: &PKey<Private>) -> Result<Vec<u8>, String> {
    let ec = key
        .ec_key()
        .map_err(|e| format!("读取 P-256 私钥失败: {e}"))?;
    p256_public_from_key(&ec, ec.group())
}

/// 由 65 字节未压缩点重建公钥。
/// `PKey::public_key_from_raw_bytes(.., Id::EC)` 在 OpenSSL 3 上不受支持（和裸私钥同理），
/// 必须走 EC_KEY 组件构造。
fn p256_public_from_sec1(raw: &[u8]) -> Result<PKey<Public>, String> {
    if raw.len() != 65 || raw[0] != 0x04 {
        return Err("P-256 公钥必须是 65 字节未压缩点".into());
    }
    let group = p256_group()?;
    let mut ctx = BigNumContext::new().map_err(|e| format!("初始化大数上下文失败: {e}"))?;
    let point = EcPoint::from_bytes(&group, raw, &mut ctx)
        .map_err(|e| format!("解析 P-256 公钥点失败: {e}"))?;
    let key =
        EcKey::from_public_key(&group, &point).map_err(|e| format!("构造 P-256 公钥失败: {e}"))?;
    PKey::from_ec_key(key).map_err(|e| format!("封装 P-256 公钥失败: {e}"))
}

fn p256_private_from_b64(private_b64: &str) -> Result<PKey<Private>, String> {
    let raw = B64
        .decode(private_b64)
        .map_err(|e| format!("VAPID 私钥不是合法 base64url: {e}"))?;
    p256_private_from_raw(&raw)
}

fn p256_public_from_b64(public_b64: &str) -> Result<PKey<Public>, String> {
    let raw = B64
        .decode(public_b64)
        .map_err(|e| format!("VAPID 公钥不是合法 base64url: {e}"))?;
    p256_public_from_sec1(&raw).map_err(|e| format!("VAPID 公钥不是合法 P-256 点: {e}"))
}

/// ECDSA DER 签名 → JWS ES256 要求的定长 r||s（各 32 字节）。
fn ecdsa_der_to_raw(der: &[u8]) -> Result<Vec<u8>, String> {
    let sig = EcdsaSig::from_der(der).map_err(|e| format!("ECDSA 签名 DER 解析失败: {e}"))?;
    let r = sig.r().to_vec();
    let s = sig.s().to_vec();
    let mut out = vec![0u8; 64];
    out[32 - r.len()..32].copy_from_slice(&r);
    out[64 - s.len()..].copy_from_slice(&s);
    Ok(out)
}

fn ecdsa_raw_to_der(raw: &[u8]) -> Result<Vec<u8>, String> {
    if raw.len() != 64 {
        return Err("ES256 签名必须是 64 字节 r||s".into());
    }
    let r = BigNum::from_slice(&raw[..32]).map_err(|e| e.to_string())?;
    let s = BigNum::from_slice(&raw[32..]).map_err(|e| e.to_string())?;
    EcdsaSig::from_private_components(r, s)
        .and_then(|sig| sig.to_der())
        .map_err(|e| format!("ECDSA 签名转 DER 失败: {e}"))
}

/// 推送服务 origin：VAPID JWT 的 `aud` 必须是推送服务的 scheme://host[:port]。
pub fn endpoint_audience(endpoint: &str) -> Result<String, String> {
    let url = url::Url::parse(endpoint).map_err(|e| format!("endpoint 不是合法 URL: {e}"))?;
    let host = url.host_str().ok_or("endpoint 缺少 host")?;
    let mut aud = format!("{}://{}", url.scheme(), host);
    if let Some(port) = url.port() {
        aud.push(':');
        aud.push_str(&port.to_string());
    }
    Ok(aud)
}

/// 生成 `Authorization: vapid t=<jwt>,k=<pub>` 头值。
/// `now_secs` 显式传入，测试可固定时间；生产用 `chrono::Utc::now().timestamp()`。
pub fn vapid_authorization(
    endpoint: &str,
    private_b64: &str,
    public_b64: &str,
    subject: &str,
    now_secs: i64,
) -> Result<String, String> {
    let aud = endpoint_audience(endpoint)?;
    let header = json!({"typ": "JWT", "alg": "ES256"});
    let claims = json!({
        "aud": aud,
        "exp": now_secs + VAPID_TTL_SECS,
        "sub": subject,
    });
    let signing_input = format!(
        "{}.{}",
        B64.encode(serde_json::to_vec(&header).map_err(|e| e.to_string())?),
        B64.encode(serde_json::to_vec(&claims).map_err(|e| e.to_string())?)
    );
    let key = p256_private_from_b64(private_b64)?;
    // OpenSSL 输出 DER 签名，JWS ES256 要求定长 r||s（各 32 字节），必须转换。
    let mut signer = EcSigner::new(MessageDigest::sha256(), &key)
        .map_err(|e| format!("初始化 ES256 签名器失败: {e}"))?;
    signer
        .update(signing_input.as_bytes())
        .map_err(|e| format!("ES256 签名输入失败: {e}"))?;
    let der = signer
        .sign_to_vec()
        .map_err(|e| format!("ES256 签名失败: {e}"))?;
    let raw_sig = ecdsa_der_to_raw(&der)?;
    let token = format!("{signing_input}.{}", B64.encode(raw_sig));
    Ok(format!("vapid t={token}, k={public_b64}"))
}

/// 校验一个 VAPID JWT（测试与诊断用）：签名、aud、sub、exp。
pub fn verify_vapid_token(
    token: &str,
    public_b64: &str,
    now_secs: i64,
) -> Result<serde_json::Value, String> {
    let mut parts = token.split('.');
    let (h, c, s) = match (parts.next(), parts.next(), parts.next(), parts.next()) {
        (Some(h), Some(c), Some(s), None) => (h, c, s),
        _ => return Err("token 不是三段式 JWT".into()),
    };
    let sig_bytes = B64.decode(s).map_err(|e| e.to_string())?;
    let der = ecdsa_raw_to_der(&sig_bytes)?;
    let key = p256_public_from_b64(public_b64)?;
    let mut verifier = EcVerifier::new(MessageDigest::sha256(), &key)
        .map_err(|e| format!("初始化 ES256 校验器失败: {e}"))?;
    verifier
        .update(format!("{h}.{c}").as_bytes())
        .map_err(|e| e.to_string())?;
    if !verifier.verify(&der).map_err(|e| e.to_string())? {
        return Err("VAPID 签名校验失败".into());
    }
    let claims: serde_json::Value =
        serde_json::from_slice(&B64.decode(c).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    if let Some(exp) = claims.get("exp").and_then(|v| v.as_i64()) {
        if exp <= now_secs {
            return Err("VAPID token 已过期".into());
        }
    }
    Ok(claims)
}

// ===== 纯函数：HKDF / 载荷加密 =====

fn hkdf_extract(salt: &[u8], ikm: &[u8]) -> [u8; 32] {
    let mut mac = HmacSha256::new_from_slice(salt).expect("HMAC 接受任意长度 key");
    mac.update(ikm);
    let out = mac.finalize().into_bytes();
    let mut prk = [0u8; 32];
    prk.copy_from_slice(&out);
    prk
}

/// RFC 5869 HKDF-Expand，输出长度 ≤ 255*32。
fn hkdf_expand(prk: &[u8], info: &[u8], len: usize) -> Vec<u8> {
    let mut okm = Vec::with_capacity(len);
    let mut prev: Vec<u8> = Vec::new();
    let mut counter = 1u8;
    while okm.len() < len {
        let mut mac = HmacSha256::new_from_slice(prk).expect("HMAC 接受任意长度 key");
        mac.update(&prev);
        mac.update(info);
        mac.update(&[counter]);
        prev = mac.finalize().into_bytes().to_vec();
        okm.extend_from_slice(&prev);
        counter = counter.wrapping_add(1);
    }
    okm.truncate(len);
    okm
}

struct ContentKeys {
    cek: [u8; 16],
    nonce: [u8; 12],
}

/// RFC 8291 §3.4 + RFC 8188 §2.2 的密钥派生。
fn derive_content_keys(
    ecdh_secret: &[u8],
    auth_secret: &[u8],
    salt: &[u8],
    ua_public: &[u8],
    as_public: &[u8],
) -> ContentKeys {
    let prk_key = hkdf_extract(auth_secret, ecdh_secret);
    let mut key_info = Vec::with_capacity(19 + 65 + 65);
    key_info.extend_from_slice(b"WebPush: info\x00");
    key_info.extend_from_slice(ua_public);
    key_info.extend_from_slice(as_public);
    let ikm = hkdf_expand(&prk_key, &key_info, 32);
    let prk = hkdf_extract(salt, &ikm);
    let cek = hkdf_expand(&prk, b"Content-Encoding: aes128gcm\x00", 16);
    let nonce = hkdf_expand(&prk, b"Content-Encoding: nonce\x00", 12);
    let mut cek_arr = [0u8; 16];
    cek_arr.copy_from_slice(&cek);
    let mut nonce_arr = [0u8; 12];
    nonce_arr.copy_from_slice(&nonce);
    ContentKeys {
        cek: cek_arr,
        nonce: nonce_arr,
    }
}

/// 用指定盐与指定应用服务器私钥加密（测试用；生产走 `encrypt_web_push`）。
/// 输出即 HTTP body：`salt(16) || rs(4) || idlen(1) || as_public(65) || ciphertext`。
pub fn encrypt_web_push_with(
    payload: &[u8],
    ua_public_sec1: &[u8],
    auth_secret: &[u8],
    salt: &[u8],
    as_private_raw: &[u8],
) -> Result<Vec<u8>, String> {
    if payload.is_empty() {
        return Err("空载荷".into());
    }
    if payload.len() > MAX_PAYLOAD {
        return Err(format!("载荷超过 {MAX_PAYLOAD} 字节上限"));
    }
    if salt.len() != 16 {
        return Err("salt 必须是 16 字节".into());
    }
    if auth_secret.len() != 16 {
        return Err("auth secret 必须是 16 字节".into());
    }
    if ua_public_sec1.len() != 65 || ua_public_sec1[0] != 0x04 {
        return Err("ua_public 必须是 65 字节未压缩点".into());
    }
    let as_private = p256_private_from_raw(as_private_raw)?;
    let as_public = p256_public_of(&as_private)?;
    let ua_public =
        p256_public_from_sec1(ua_public_sec1).map_err(|e| format!("ua_public 非法: {e}"))?;
    let mut deriver = Deriver::new(&as_private).map_err(|e| format!("初始化 ECDH 失败: {e}"))?;
    deriver
        .set_peer(&ua_public)
        .map_err(|e| format!("设置 ECDH 对端公钥失败: {e}"))?;
    let shared = deriver
        .derive_to_vec()
        .map_err(|e| format!("ECDH 共享密钥计算失败: {e}"))?;
    let keys = derive_content_keys(&shared, auth_secret, salt, ua_public_sec1, &as_public);

    use aes_gcm::aead::{Aead, KeyInit};
    let cipher = aes_gcm::Aes128Gcm::new_from_slice(&keys.cek).map_err(|e| e.to_string())?;
    let nonce = aes_gcm::Nonce::from(keys.nonce);
    let mut plaintext = payload.to_vec();
    // 单记录：最后一个（也是唯一一个）记录的分隔符是 0x02。
    plaintext.push(0x02);
    let ciphertext = cipher
        .encrypt(&nonce, plaintext.as_ref())
        .map_err(|e| format!("AES-128-GCM 加密失败: {e}"))?;

    let mut body = Vec::with_capacity(16 + 4 + 1 + 65 + ciphertext.len());
    body.extend_from_slice(salt);
    body.extend_from_slice(&RECORD_SIZE.to_be_bytes());
    let as_public_len =
        u8::try_from(as_public.len()).map_err(|_| "应用服务器公钥长度超出 u8".to_string())?;
    body.push(as_public_len);
    body.extend_from_slice(&as_public);
    body.extend_from_slice(&ciphertext);
    Ok(body)
}

/// 生产路径：随机盐 + 随机应用服务器私钥。
pub fn encrypt_web_push(
    payload: &[u8],
    ua_public_sec1: &[u8],
    auth_secret: &[u8],
) -> Result<Vec<u8>, String> {
    let mut salt = [0u8; 16];
    openssl::rand::rand_bytes(&mut salt).map_err(|e| format!("生成 salt 失败: {e}"))?;
    let (private_b64, _) = generate_vapid_keys()?;
    let as_private = B64
        .decode(private_b64)
        .map_err(|e| format!("生成的 P-256 私钥解码失败: {e}"))?;
    encrypt_web_push_with(payload, ua_public_sec1, auth_secret, &salt, &as_private)
}

// ===== 投递层 =====

/// 订阅行的最小投递视图（不把 endpoint 写进日志）。
pub struct PushTarget {
    pub id: Uuid,
    pub endpoint: String,
    pub p256dh: String,
    pub auth: String,
}

pub enum SendOutcome {
    Delivered { status: u16 },
    Gone { status: u16, detail: String },
    Failed { status: Option<u16>, detail: String },
}

/// 发送一条 Web Push。404/410 视为订阅已失效，由调用方删除。
pub async fn send_web_push(
    client: &reqwest::Client,
    endpoint: &str,
    p256dh_b64: &str,
    auth_b64: &str,
    vapid_private_b64: &str,
    vapid_public_b64: &str,
    subject: &str,
    payload: &serde_json::Value,
) -> SendOutcome {
    let ua_public = match B64.decode(p256dh_b64) {
        Ok(v) if v.len() == 65 => v,
        _ => {
            return SendOutcome::Failed {
                status: None,
                detail: "p256dh 不是 65 字节未压缩点".into(),
            }
        }
    };
    let auth_secret = match B64.decode(auth_b64) {
        Ok(v) if v.len() == 16 => v,
        _ => {
            return SendOutcome::Failed {
                status: None,
                detail: "auth secret 不是 16 字节".into(),
            }
        }
    };
    let body = match encrypt_web_push(
        &serde_json::to_vec(payload).unwrap_or_default(),
        &ua_public,
        &auth_secret,
    ) {
        Ok(b) => b,
        Err(e) => {
            return SendOutcome::Failed {
                status: None,
                detail: e,
            }
        }
    };
    let authz = match vapid_authorization(
        endpoint,
        vapid_private_b64,
        vapid_public_b64,
        subject,
        chrono::Utc::now().timestamp(),
    ) {
        Ok(v) => v,
        Err(e) => {
            return SendOutcome::Failed {
                status: None,
                detail: e,
            }
        }
    };

    let resp = client
        .post(endpoint)
        .header("Authorization", authz)
        .header("Content-Encoding", "aes128gcm")
        .header("Content-Type", "application/octet-stream")
        .header("TTL", "300")
        .header("Urgency", "normal")
        .body(body)
        .timeout(std::time::Duration::from_secs(10))
        .send()
        .await;

    match resp {
        Ok(r) => {
            let status = r.status().as_u16();
            match status {
                200..=299 => SendOutcome::Delivered { status },
                404 | 410 => SendOutcome::Gone {
                    status,
                    detail: format!("推送服务返回 {status}：订阅已失效"),
                },
                other => {
                    let text = r.text().await.unwrap_or_default();
                    let text: String = text.chars().take(200).collect();
                    SendOutcome::Failed {
                        status: Some(other),
                        detail: format!("{other}: {text}"),
                    }
                }
            }
        }
        Err(e) => SendOutcome::Failed {
            status: None,
            detail: format!("请求失败: {e}"),
        },
    }
}

// ===== HTTP 层 =====

#[derive(Debug, Deserialize)]
pub struct PushKeysPayload {
    pub p256dh: String,
    pub auth: String,
}

#[derive(Debug, Deserialize)]
pub struct SubscribeRequest {
    pub endpoint: String,
    pub keys: PushKeysPayload,
    pub locale: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UnsubscribeRequest {
    pub endpoint: String,
}

#[derive(Debug, Deserialize)]
pub struct TestPushRequest {
    pub channel_type: Option<String>,
    pub title: Option<String>,
    pub content: Option<String>,
    pub target_user_id: Option<String>,
    /// 点击通知后跳转的前端路径（默认 /dashboard）。
    pub url: Option<String>,
}

fn tenant_of(claims: &Claims) -> Option<Uuid> {
    claims
        .tenant_id
        .as_deref()
        .and_then(|t| Uuid::parse_str(t).ok())
        .filter(|t| !t.is_nil())
}

fn user_of(claims: &Claims) -> Option<Uuid> {
    Uuid::parse_str(claims.sub.trim()).ok()
}

fn err(code: u16, message: &str) -> Response {
    let status = StatusCode::from_u16(code).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    (
        status,
        Json(json!({"success": false, "message": message, "data": null, "code": code})),
    )
        .into_response()
}

/// 读取或惰性生成租户 VAPID 密钥。必须在已建立的 RLS 事务内调用。
async fn load_or_create_vapid(
    scope: &mut topems_shared_db::scope::ScopedTxn<'_>,
    tenant_id: Uuid,
) -> Result<(String, String, String), String> {
    let existing = sqlx::query(
        "SELECT vapid_public_key, vapid_private_key, subject \
         FROM communication.web_push_settings WHERE tenant_id = $1",
    )
    .bind(tenant_id)
    .fetch_optional(&mut *scope)
    .await
    .map_err(|e| format!("读取 VAPID 密钥失败: {e}"))?;

    if let Some(row) = existing {
        return Ok((
            row.get::<String, _>("vapid_private_key"),
            row.get::<String, _>("vapid_public_key"),
            row.get::<String, _>("subject"),
        ));
    }

    let (private_b64, public_b64) = generate_vapid_keys()?;
    sqlx::query(
        "INSERT INTO communication.web_push_settings (tenant_id, vapid_public_key, vapid_private_key) \
         VALUES ($1, $2, $3) ON CONFLICT (tenant_id) DO NOTHING",
    )
    .bind(tenant_id)
    .bind(&public_b64)
    .bind(&private_b64)
    .execute(&mut *scope)
    .await
    .map_err(|e| format!("写入 VAPID 密钥失败: {e}"))?;

    // 并发首次调用：可能是别的请求先插入，回读以取同一份。
    let row = sqlx::query(
        "SELECT vapid_public_key, vapid_private_key, subject \
         FROM communication.web_push_settings WHERE tenant_id = $1",
    )
    .bind(tenant_id)
    .fetch_one(&mut *scope)
    .await
    .map_err(|e| format!("回读 VAPID 密钥失败: {e}"))?;
    Ok((
        row.get::<String, _>("vapid_private_key"),
        row.get::<String, _>("vapid_public_key"),
        row.get::<String, _>("subject"),
    ))
}

/// `GET /notification/push-config`：真实配置（前端据此决定是否展示订阅开关）。
#[utoipa::path(
    get,
    security(("BearerAuth" = ["communication:notification:read"])),
    path = "/notification/push-config",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 401, description = "Unauthorized")
    ),
    tag = "notification"
)]
pub async fn get_push_config(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> Response {
    let (Some(tenant_id), Some(user_id)) = (tenant_of(&claims), user_of(&claims)) else {
        return err(400, "缺少租户或用户上下文：无法读取推送配置");
    };
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return err(500, "数据库事务不可用");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return err(500, &format!("建立 RLS 事务作用域失败: {e}")),
    };
    let vapid = match load_or_create_vapid(&mut scope, tenant_id).await {
        Ok(v) => v,
        Err(e) => return err(500, &e),
    };
    let count: i64 = match sqlx::query_scalar(
        "SELECT COUNT(*) FROM communication.notification_push_subscriptions \
         WHERE tenant_id = $1 AND user_id = $2 AND enabled",
    )
    .bind(tenant_id)
    .bind(user_id)
    .fetch_one(&mut scope)
    .await
    {
        Ok(c) => c,
        Err(e) => return err(500, &format!("统计推送订阅失败: {e}")),
    };

    Json(json!({
        "success": true,
        "message": "ok",
        "data": {
            "web_push_enabled": count > 0,
            "vapid_public_key": vapid.1,
            "subscription_count": count,
            "quiet_hours_start": null,
            "quiet_hours_end": null,
            "timezone": null
        },
        "code": 200
    }))
    .into_response()
}

/// `POST /notification/push-config/subscriptions`：登记浏览器订阅（endpoint 唯一，重复即续期）。
#[utoipa::path(
    post,
    security(("BearerAuth" = ["communication:notification:read"])),
    path = "/notification/push-config/subscriptions",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request")
    ),
    tag = "notification"
)]
pub async fn subscribe_push(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Json(req): Json<SubscribeRequest>,
) -> Response {
    let (Some(tenant_id), Some(user_id)) = (tenant_of(&claims), user_of(&claims)) else {
        return err(400, "缺少租户或用户上下文：无法登记推送订阅");
    };
    if req.endpoint.len() > 2048 || !req.endpoint.starts_with("https://") {
        return err(400, "endpoint 必须是 https URL 且不超过 2048 字符");
    }
    let p256dh_len = B64.decode(&req.keys.p256dh).map(|v| v.len()).unwrap_or(0);
    let auth_len = B64.decode(&req.keys.auth).map(|v| v.len()).unwrap_or(0);
    if p256dh_len != 65 || auth_len != 16 {
        return err(
            400,
            "keys.p256dh / keys.auth 不是合法的 PushSubscription 密钥",
        );
    }
    let user_agent = headers
        .get("user-agent")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.chars().take(300).collect::<String>());
    let locale = req.locale.map(|l| l.chars().take(20).collect::<String>());

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return err(500, "数据库事务不可用");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return err(500, &format!("建立 RLS 事务作用域失败: {e}")),
    };
    let row = sqlx::query(
        "INSERT INTO communication.notification_push_subscriptions \
         (tenant_id, user_id, endpoint, p256dh, auth, locale, user_agent) \
         VALUES ($1,$2,$3,$4,$5,$6,$7) \
         ON CONFLICT ON CONSTRAINT uq_notification_push_subscriptions_endpoint DO UPDATE SET \
           user_id = EXCLUDED.user_id, p256dh = EXCLUDED.p256dh, auth = EXCLUDED.auth, \
           locale = EXCLUDED.locale, user_agent = EXCLUDED.user_agent, \
           enabled = true, last_seen_at = NOW() \
         RETURNING id, created_at::timestamptz AS created_at",
    )
    .bind(tenant_id)
    .bind(user_id)
    .bind(&req.endpoint)
    .bind(&req.keys.p256dh)
    .bind(&req.keys.auth)
    .bind(locale)
    .bind(user_agent)
    .fetch_one(&mut scope)
    .await;

    match row {
        Ok(r) => Json(json!({
            "success": true,
            "message": "订阅已登记",
            "data": {
                "id": r.get::<Uuid, _>("id"),
                "created_at": r.get::<chrono::DateTime<chrono::Utc>, _>("created_at"),
                "endpoint_origin": endpoint_audience(&req.endpoint).unwrap_or_default()
            },
            "code": 200
        }))
        .into_response(),
        Err(e) => err(500, &format!("登记订阅失败: {e}")),
    }
}

/// `DELETE /notification/push-config/subscriptions`：退订（只影响本人）。
#[utoipa::path(
    delete,
    security(("BearerAuth" = ["communication:notification:read"])),
    path = "/notification/push-config/subscriptions",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request")
    ),
    tag = "notification"
)]
pub async fn unsubscribe_push(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<UnsubscribeRequest>,
) -> Response {
    let (Some(tenant_id), Some(user_id)) = (tenant_of(&claims), user_of(&claims)) else {
        return err(400, "缺少租户或用户上下文：无法退订");
    };
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return err(500, "数据库事务不可用");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return err(500, &format!("建立 RLS 事务作用域失败: {e}")),
    };
    let deleted = match sqlx::query(
        "DELETE FROM communication.notification_push_subscriptions \
         WHERE tenant_id = $1 AND user_id = $2 AND endpoint = $3",
    )
    .bind(tenant_id)
    .bind(user_id)
    .bind(&req.endpoint)
    .execute(&mut scope)
    .await
    {
        Ok(r) => r.rows_affected(),
        Err(e) => return err(500, &format!("退订推送失败: {e}")),
    };

    Json(json!({
        "success": true,
        "message": if deleted > 0 { "已退订" } else { "未找到该订阅" },
        "data": {"removed": deleted},
        "code": 200
    }))
    .into_response()
}

/// `GET /notification/push-config/subscriptions`：本人订阅列表（endpoint 只回 origin）。
#[utoipa::path(
    get,
    security(("BearerAuth" = ["communication:notification:read"])),
    path = "/notification/push-config/subscriptions",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request")
    ),
    tag = "notification"
)]
pub async fn list_push_subscriptions(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> Response {
    let (Some(tenant_id), Some(user_id)) = (tenant_of(&claims), user_of(&claims)) else {
        return err(400, "缺少租户或用户上下文：无法读取订阅");
    };
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return err(500, "数据库事务不可用");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return err(500, &format!("建立 RLS 事务作用域失败: {e}")),
    };
    let rows = match sqlx::query(
        "SELECT id, endpoint, locale, enabled, failure_count, last_error, \
                created_at::timestamptz AS created_at, last_seen_at::timestamptz AS last_seen_at \
         FROM communication.notification_push_subscriptions \
         WHERE tenant_id = $1 AND user_id = $2 \
         ORDER BY last_seen_at DESC",
    )
    .bind(tenant_id)
    .bind(user_id)
    .fetch_all(&mut scope)
    .await
    {
        Ok(r) => r,
        Err(e) => return err(500, &format!("读取推送订阅失败: {e}")),
    };

    let items: Vec<serde_json::Value> = rows
        .iter()
        .map(|r| {
            let endpoint: String = r.get("endpoint");
            json!({
                "id": r.get::<Uuid, _>("id"),
                "endpoint_origin": endpoint_audience(&endpoint).unwrap_or_default(),
                "locale": r.get::<Option<String>, _>("locale"),
                "enabled": r.get::<bool, _>("enabled"),
                "failure_count": r.get::<i32, _>("failure_count"),
                "last_error": r.get::<Option<String>, _>("last_error"),
                "created_at": r.get::<chrono::DateTime<chrono::Utc>, _>("created_at"),
                "last_seen_at": r.get::<chrono::DateTime<chrono::Utc>, _>("last_seen_at")
            })
        })
        .collect();

    Json(json!({
        "success": true, "message": "ok",
        "data": {"items": items, "total": items.len()},
        "code": 200
    }))
    .into_response()
}

/// `POST /notification/push-config/test`：真投递一条。默认发给自己；
/// 指定他人 `target_user_id` 需要 `communication:admin`。
// gate: 含 communication:admin 越权分支（向他人投递）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["communication:notification:read"])),
    path = "/notification/push-config/test",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 403, description = "Forbidden")
    ),
    tag = "notification"
)]
pub async fn test_push(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<TestPushRequest>,
) -> Response {
    let (Some(tenant_id), Some(self_user)) = (tenant_of(&claims), user_of(&claims)) else {
        return err(400, "缺少租户或用户上下文：无法发送测试推送");
    };
    let target_user = match req.target_user_id.as_deref() {
        Some(raw) if !raw.trim().is_empty() => match Uuid::parse_str(raw.trim()) {
            Ok(u) if u == self_user => self_user,
            Ok(u) => {
                let is_admin = claims.is_superuser
                    || claims
                        .permissions
                        .iter()
                        .any(|p| p == "communication:admin");
                if !is_admin {
                    return err(403, "向其他用户发送测试推送需要 communication:admin");
                }
                u
            }
            Err(_) => return err(400, "target_user_id 不是合法 UUID"),
        },
        _ => self_user,
    };

    // 第一段事务：取订阅与 VAPID 密钥，然后立刻释放（HTTP 投递不能占着请求事务）。
    let (targets, vapid_private, public_b64, subject) = {
        let mut guard = txn_arc.lock().await;
        let Some(txn) = guard.as_mut() else {
            return err(500, "数据库事务不可用");
        };
        let mut scope = match db.scope_with(txn).await {
            Ok(s) => s,
            Err(e) => return err(500, &format!("建立 RLS 事务作用域失败: {e}")),
        };
        let vapid = match load_or_create_vapid(&mut scope, tenant_id).await {
            Ok(v) => v,
            Err(e) => return err(500, &e),
        };
        let rows = sqlx::query(
            "SELECT id, endpoint, p256dh, auth \
             FROM communication.notification_push_subscriptions \
             WHERE tenant_id = $1 AND user_id = $2 AND enabled AND failure_count < 5",
        )
        .bind(tenant_id)
        .bind(target_user)
        .fetch_all(&mut scope)
        .await;
        let rows = match rows {
            Ok(r) => r,
            Err(e) => return err(500, &format!("读取订阅失败: {e}")),
        };
        let targets: Vec<PushTarget> = rows
            .iter()
            .map(|r| PushTarget {
                id: r.get("id"),
                endpoint: r.get("endpoint"),
                p256dh: r.get("p256dh"),
                auth: r.get("auth"),
            })
            .collect();
        (targets, vapid.0, vapid.1, vapid.2)
    };

    if targets.is_empty() {
        // 无可用订阅属于业务冲突（前端需要先开启浏览器通知），不能以 200 掩盖
        return (
            StatusCode::CONFLICT,
            Json(json!({
                "success": false,
                "message": "该用户没有可用的浏览器推送订阅：先在前端完成「开启浏览器通知」",
                "data": {"channel_type": req.channel_type.unwrap_or_else(|| "web".into()),
                         "delivered": 0, "failed": 0, "removed": 0, "results": []},
                "code": 409
            })),
        )
            .into_response();
    }

    let title = req
        .title
        .filter(|t| !t.trim().is_empty())
        .unwrap_or_else(|| "测试通知".to_string());
    let body = req
        .content
        .unwrap_or_else(|| "这是一条来自 TOPEMS 的测试推送".to_string());
    let payload = json!({
        "title": title,
        "body": body,
        "icon": "/icons/icon-192x192.png",
        "badge": "/icons/icon-72x72.png",
        "tag": "topems-test-push",
        "data": {"url": req.url.unwrap_or_else(|| "/dashboard".into())}
    });
    let client = reqwest::Client::new();
    let mut delivered = 0u32;
    let mut failed = 0u32;
    let mut removed = 0u32;
    let mut results = Vec::new();
    let mut gone_ids: Vec<Uuid> = Vec::new();
    let mut failed_ids: Vec<(Uuid, String)> = Vec::new();

    for t in &targets {
        let outcome = send_web_push(
            &client,
            &t.endpoint,
            &t.p256dh,
            &t.auth,
            &vapid_private,
            &public_b64,
            &subject,
            &payload,
        )
        .await;
        let origin = endpoint_audience(&t.endpoint).unwrap_or_default();
        match outcome {
            SendOutcome::Delivered { status } => {
                delivered += 1;
                results.push(
                    json!({"endpoint_origin": origin, "status": status, "result": "delivered"}),
                );
            }
            SendOutcome::Gone { status, detail } => {
                removed += 1;
                gone_ids.push(t.id);
                results.push(json!({"endpoint_origin": origin, "status": status, "result": "removed", "detail": detail}));
            }
            SendOutcome::Failed { status, detail } => {
                failed += 1;
                failed_ids.push((t.id, detail.clone()));
                results.push(json!({"endpoint_origin": origin, "status": status, "result": "failed", "detail": detail}));
            }
        }
    }

    // 第二段事务：失效订阅删除、失败计数累加。投递已发生，记账失败只降级（记日志），
    // 不改写本次投递结果。
    {
        let mut guard = txn_arc.lock().await;
        if let Some(txn) = guard.as_mut() {
            match db.scope_with(txn).await {
                Ok(mut scope) => {
                    for id in &gone_ids {
                        if let Err(e) = sqlx::query(
                            "DELETE FROM communication.notification_push_subscriptions WHERE id = $1 AND tenant_id = $2",
                        )
                        .bind(id)
                        .bind(tenant_id)
                        .execute(&mut scope)
                        .await
                        {
                            tracing::warn!("清理失效推送订阅失败（id={id}）: {e}");
                        }
                    }
                    for (id, detail) in &failed_ids {
                        if let Err(e) = sqlx::query(
                            "UPDATE communication.notification_push_subscriptions \
                             SET failure_count = failure_count + 1, last_error = $3 \
                             WHERE id = $1 AND tenant_id = $2",
                        )
                        .bind(id)
                        .bind(tenant_id)
                        .bind(detail.chars().take(200).collect::<String>())
                        .execute(&mut scope)
                        .await
                        {
                            tracing::warn!("累加推送失败计数失败（id={id}）: {e}");
                        }
                    }
                }
                Err(e) => tracing::warn!("web_push 投递后记账跳过：建立事务作用域失败: {e}"),
            }
        } else {
            tracing::warn!("web_push 投递后记账跳过：数据库事务不可用");
        }
    }

    let body = json!({
        "success": delivered > 0,
        "message": format!("已投递 {delivered} 台设备，失败 {failed}，清理失效订阅 {removed}"),
        "data": {
            "channel_type": "web",
            "sent_at": chrono::Utc::now().to_rfc3339(),
            "delivered": delivered,
            "failed": failed,
            "removed": removed,
            "results": results
        },
        "code": if delivered > 0 { 200 } else { 502 }
    });
    // 一台都没投递成功、但有失败 → 上游推送服务整体不可用，按 502 上报（部分成功仍 200）
    if delivered == 0 && failed > 0 {
        return (StatusCode::BAD_GATEWAY, Json(body)).into_response();
    }
    Json(body).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    // RFC 8291 Appendix A 官方测试向量（字节级对照，不是自说自话的 round-trip）。
    const RFC_PLAINTEXT: &str = "V2hlbiBJIGdyb3cgdXAsIEkgd2FudCB0byBiZSBhIHdhdGVybWVsb24";
    const RFC_AS_PRIVATE: &str = "yfWPiYE-n46HLnH0KqZOF1fJJU3MYrct3AELtAQ-oRw";
    const RFC_AS_PUBLIC: &str =
        "BP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27mlmlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A8";
    const RFC_UA_PUBLIC: &str =
        "BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4";
    const RFC_SALT: &str = "DGv6ra1nlYgDCS1FRnbzlw";
    const RFC_AUTH: &str = "BTBZMqHH6r4Tts7J_aSIgg";
    const RFC_CIPHERTEXT: &str =
        "8pfeW0KbunFT06SuDKoJH9Ql87S1QUrdirN6GcG7sFz1y1sqLgVi1VhjVkHsUoEsbI_0LpXMuGvnzQ";

    #[test]
    fn rfc8291_appendix_a_byte_exact() {
        let plaintext = B64.decode(RFC_PLAINTEXT).unwrap();
        let ua_public = B64.decode(RFC_UA_PUBLIC).unwrap();
        let auth = B64.decode(RFC_AUTH).unwrap();
        let salt = B64.decode(RFC_SALT).unwrap();
        let as_private_raw = B64.decode(RFC_AS_PRIVATE).unwrap();

        let body =
            encrypt_web_push_with(&plaintext, &ua_public, &auth, &salt, &as_private_raw).unwrap();

        let mut expected = Vec::new();
        expected.extend_from_slice(&salt);
        expected.extend_from_slice(&[0x00, 0x00, 0x10, 0x00]);
        expected.push(65);
        expected.extend_from_slice(&B64.decode(RFC_AS_PUBLIC).unwrap());
        expected.extend_from_slice(&B64.decode(RFC_CIPHERTEXT).unwrap());
        assert_eq!(body, expected, "输出必须与 RFC 8291 Appendix A 逐字节一致");
    }

    #[test]
    fn vapid_jwt_is_es256_and_verifiable() {
        let (private_b64, public_b64) = generate_vapid_keys().unwrap();
        let endpoint = "https://fcm.googleapis.com/fcm/send/abc123";
        let authz = vapid_authorization(
            endpoint,
            &private_b64,
            &public_b64,
            "mailto:ops@topems.local",
            1_800_000_000,
        )
        .unwrap();
        assert!(authz.starts_with("vapid t="));
        let token = authz
            .strip_prefix("vapid t=")
            .unwrap()
            .split(',')
            .next()
            .unwrap();
        let claims = verify_vapid_token(token, &public_b64, 1_799_999_000).unwrap();
        assert_eq!(claims["aud"], "https://fcm.googleapis.com");
        assert_eq!(claims["sub"], "mailto:ops@topems.local");
        // 过期必须被拒
        assert!(verify_vapid_token(token, &public_b64, 1_800_043_200).is_err());
    }

    /// 固定 RFC 向量往返：不依赖随机密钥源，消除 #2035 这类「恰好随机到短标量」的 flaky。
    #[test]
    fn vapid_jwt_fixed_rfc_vector_roundtrip() {
        let endpoint = "https://fcm.googleapis.com/fcm/send/abc123";
        let authz = vapid_authorization(
            endpoint,
            RFC_AS_PRIVATE,
            RFC_AS_PUBLIC,
            "mailto:ops@topems.local",
            1_800_000_000,
        )
        .unwrap();
        let token = authz
            .strip_prefix("vapid t=")
            .unwrap()
            .split(',')
            .next()
            .unwrap();
        let claims = verify_vapid_token(token, RFC_AS_PUBLIC, 1_799_999_000).unwrap();
        assert_eq!(claims["aud"], "https://fcm.googleapis.com");
        assert_eq!(claims["sub"], "mailto:ops@topems.local");
    }

    /// 生成的私钥必须是定长 32 字节（导出侧左补零契约，#2035）。
    #[test]
    fn generated_vapid_private_is_padded_32_bytes() {
        for _ in 0..20 {
            let (private_b64, _) = generate_vapid_keys().unwrap();
            let raw = B64.decode(&private_b64).unwrap();
            assert_eq!(
                raw.len(),
                32,
                "生成私钥必须补齐到 32 字节，实际 {}",
                raw.len()
            );
        }
    }

    /// 去前导零的短标量（历史/外部落库形态）重建时左补齐，不应被长度校验拒收。
    #[test]
    fn private_raw_short_scalar_is_left_padded() {
        let full = B64.decode(RFC_AS_PRIVATE).unwrap();
        // 取后 31 字节作为短标量输入（31 字节 < 2^248 < P-256 阶，合法）。
        let short = &full[1..];
        assert_eq!(short.len(), 31);
        let key = p256_private_from_raw(short).expect("31 字节短标量应被左补齐接受");
        let public = p256_public_of(&key).unwrap();
        assert_eq!(public.len(), 65);
        assert_eq!(public[0], 0x04);
        // 空与超长仍必须拒收。
        assert!(p256_private_from_raw(&[]).is_err());
        assert!(p256_private_from_raw(&[0u8; 33]).is_err());
    }

    #[test]
    fn audience_strips_path_and_keeps_port() {
        assert_eq!(
            endpoint_audience("https://fcm.googleapis.com/fcm/send/x").unwrap(),
            "https://fcm.googleapis.com"
        );
        assert_eq!(
            endpoint_audience("https://localhost:8443/push").unwrap(),
            "https://localhost:8443"
        );
        assert!(endpoint_audience("not a url").is_err());
    }

    /// 端到端投递测试：本地起 HTTP 端点扮演推送服务，调用真实 send_web_push，
    /// 再把收到的密文用「浏览器侧私钥」解回来。覆盖：VAPID 头、aes128gcm 头、
    /// 密文可解密、payload 逐字一致。除 FCM 网络外，链路与生产同一条。
    #[tokio::test]
    async fn send_web_push_reaches_endpoint_and_decrypts() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::sync::{Arc, Mutex};

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let captured: Arc<Mutex<Option<(String, Vec<u8>)>>> = Arc::new(Mutex::new(None));
        let captured_clone = captured.clone();

        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = Vec::new();
            let mut chunk = [0u8; 4096];
            loop {
                let n = stream.read(&mut chunk).unwrap();
                if n == 0 {
                    break;
                }
                buf.extend_from_slice(&chunk[..n]);
                if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    let head = String::from_utf8_lossy(&buf[..pos]).to_string();
                    let len = head
                        .lines()
                        .find_map(|l| {
                            let (k, v) = l.split_once(':')?;
                            if k.eq_ignore_ascii_case("content-length") {
                                v.trim().parse::<usize>().ok()
                            } else {
                                None
                            }
                        })
                        .unwrap_or(0);
                    if buf.len() >= pos + 4 + len {
                        *captured_clone.lock().unwrap() =
                            Some((head, buf[pos + 4..pos + 4 + len].to_vec()));
                        break;
                    }
                }
            }
            stream
                .write_all(b"HTTP/1.1 201 Created\r\nContent-Length: 0\r\n\r\n")
                .unwrap();
        });

        // 浏览器侧密钥对（UA），以及订阅里的 auth secret
        let (ua_private_b64, ua_public_b64) = generate_vapid_keys().unwrap();
        let ua_private_raw = B64.decode(ua_private_b64).unwrap();
        let ua_public = B64.decode(ua_public_b64).unwrap();
        let mut auth = [0u8; 16];
        openssl::rand::rand_bytes(&mut auth).unwrap();
        let (vapid_private, vapid_public) = generate_vapid_keys().unwrap();
        let payload = json!({"title": "库存预警", "body": "SKU-001 低于安全库存", "data": {"url": "/wms/inventory"}});

        let outcome = send_web_push(
            &reqwest::Client::new(),
            &format!("http://{addr}/push/abc"),
            &B64.encode(&ua_public),
            &B64.encode(auth),
            &vapid_private,
            &vapid_public,
            "mailto:ops@topems.local",
            &payload,
        )
        .await;
        server.join().unwrap();

        match outcome {
            SendOutcome::Delivered { status } => assert_eq!(status, 201),
            _ => panic!("投递未成功"),
        }

        let (head, body) = captured.lock().unwrap().clone().expect("未捕获请求");
        let lower = head.to_ascii_lowercase();
        assert!(
            lower.contains("content-encoding: aes128gcm"),
            "缺 aes128gcm 头"
        );
        assert!(lower.contains("content-type: application/octet-stream"));
        assert!(lower.contains("authorization: vapid t="), "缺 VAPID 头");
        let token = head
            .lines()
            .find(|l| l.to_ascii_lowercase().starts_with("authorization:"))
            .unwrap()
            .split("t=")
            .nth(1)
            .unwrap()
            .split(',')
            .next()
            .unwrap()
            .trim();
        let claims =
            verify_vapid_token(token, &vapid_public, chrono::Utc::now().timestamp()).unwrap();
        assert_eq!(claims["aud"], format!("http://{addr}"));

        // 用 UA 私钥解回明文
        let salt = &body[0..16];
        let idlen = usize::from(body[20]);
        let as_public_bytes = &body[21..21 + idlen];
        let ciphertext = &body[21 + idlen..];
        let ua_private = p256_private_from_raw(&ua_private_raw).unwrap();
        let as_public_key = p256_public_from_sec1(as_public_bytes).unwrap();
        let mut deriver = Deriver::new(&ua_private).unwrap();
        deriver.set_peer(&as_public_key).unwrap();
        let shared = deriver.derive_to_vec().unwrap();
        let keys = derive_content_keys(&shared, &auth, salt, &ua_public, as_public_bytes);
        use aes_gcm::aead::{Aead, KeyInit};
        let cipher = aes_gcm::Aes128Gcm::new_from_slice(&keys.cek).unwrap();
        let nonce = aes_gcm::Nonce::from(keys.nonce);
        let plaintext = cipher.decrypt(&nonce, ciphertext).expect("解密失败");
        assert_eq!(*plaintext.last().unwrap(), 0x02, "缺 0x02 记录分隔符");
        let decoded: serde_json::Value =
            serde_json::from_slice(&plaintext[..plaintext.len() - 1]).unwrap();
        assert_eq!(decoded, payload);
    }

    #[test]
    fn payload_over_limit_is_rejected() {
        let (_, ua_pub) = generate_vapid_keys().unwrap();
        let ua_public = B64.decode(ua_pub).unwrap();
        // 用错长度触发校验分支（65 字节点非法时会先报 ua_public 非法，这里只验证上限分支）
        let oversized = vec![b'x'; MAX_PAYLOAD + 1];
        let err = encrypt_web_push(&oversized, &ua_public, &[0u8; 16]).unwrap_err();
        assert!(err.contains("上限"));
    }
}
