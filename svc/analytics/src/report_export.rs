//! analytics 报表中心导出的 CSV 出口（2026-12-04 导出契约）。
//!
//! 与 finance 域同一契约：接口直接返回 `text/csv; charset=utf-8` +
//! `Content-Disposition: attachment`，不落对象存储、不返回下载地址。
//! 调用方拿到 blob 自行触发下载。

use axum::http::{header, HeaderMap, HeaderValue};
use axum::response::{IntoResponse, Response};

/// 生成 CSV 文本（带 UTF-8 BOM，Excel 直接打开不乱码）。
pub fn to_csv(headers: &[&str], rows: &[Vec<String>]) -> String {
    let mut buf: Vec<u8> = Vec::new();
    {
        let mut writer = csv::WriterBuilder::new()
            .quote_style(csv::QuoteStyle::Necessary)
            .from_writer(&mut buf);
        let _ = writer.write_record(headers);
        for row in rows {
            let _ = writer.write_record(row);
        }
        let _ = writer.flush();
    }
    let body = String::from_utf8_lossy(&buf).into_owned();
    format!("\u{feff}{body}")
}

/// 把 CSV 文本包装成附件响应。
pub fn csv_attachment(filename: &str, csv: String) -> Response {
    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/csv; charset=utf-8"),
    );
    let disposition = HeaderValue::from_str(&format!("attachment; filename=\"{filename}\""))
        .unwrap_or_else(|_| HeaderValue::from_static("attachment; filename=\"report.csv\""));
    headers.insert(header::CONTENT_DISPOSITION, disposition);
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    (headers, csv).into_response()
}

/// 文件名安全化：只保留字母数字、下划线、短横线、点。
pub fn safe_filename(stem: &str, ext: &str) -> String {
    let cleaned: String = stem
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect();
    format!("{cleaned}.{ext}")
}
