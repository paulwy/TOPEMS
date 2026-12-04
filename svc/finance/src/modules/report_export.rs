//! 报表导出的统一 CSV 出口（2026-12-04 导出契约落地）。
//!
//! 契约：导出端点直接返回 `text/csv; charset=utf-8` + `Content-Disposition: attachment`，
//! 不落对象存储、不返回任何下载地址。调用方（前端）拿到 blob 自行触发下载。
//! 这样既满足「不伪造下载地址」，也不需要额外的文件服务与生命周期管理。
//!
//! 其余格式（xlsx / pdf）暂不支持：没有模板引擎与文件存储方案，统一返回 400 说明，
//! 不静默降级、也不假装生成成功。

use axum::http::{header, HeaderMap, HeaderValue};
use axum::response::{IntoResponse, Response};
use rust_decimal::Decimal;

use crate::models::{BalanceSheet, IncomeStatement};

/// 生成 CSV 文本（带 UTF-8 BOM，Excel 直接打开不乱码）。
///
/// `headers` 为列名，`rows` 为已格式化的字符串行；字段含逗号/引号/换行时按 RFC 4180 转义。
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
    // 防止中间层把 CSV 当 HTML 嗅探
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    (headers, csv).into_response()
}

/// 金额格式化：统一两位小数，空值用空字符串（不写 0 冒充有数）。
pub fn amount(value: Option<Decimal>) -> String {
    match value {
        Some(v) => format!("{v:.2}"),
        None => String::new(),
    }
}

/// 文本格式化：空值统一空字符串。
pub fn text(value: Option<String>) -> String {
    value.unwrap_or_default()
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

/// 资产负债表 → CSV 列与行（含三条合计行）。
pub fn balance_sheet_table(sheet: &BalanceSheet) -> (Vec<&'static str>, Vec<Vec<String>>) {
    let headers = vec!["类别", "科目编码", "科目名称", "金额", "期间"];
    let mut rows: Vec<Vec<String>> = Vec::new();
    let groups = [
        ("资产", &sheet.assets),
        ("负债", &sheet.liabilities),
        ("所有者权益", &sheet.equity),
    ];
    for (label, items) in groups {
        for item in items {
            rows.push(vec![
                label.to_string(),
                item.account_code.clone(),
                item.account_name.clone(),
                amount(Some(item.amount)),
                sheet.period.clone(),
            ]);
        }
    }
    for (name, value) in [
        ("资产总计", sheet.total_assets),
        ("负债合计", sheet.total_liabilities),
        ("所有者权益合计", sheet.total_equity),
    ] {
        rows.push(vec![
            "合计".to_string(),
            String::new(),
            name.to_string(),
            amount(Some(value)),
            sheet.period.clone(),
        ]);
    }
    (headers, rows)
}

/// 利润表 → CSV 列与行（含收入/费用/净利润三条合计行）。
pub fn income_statement_table(stmt: &IncomeStatement) -> (Vec<&'static str>, Vec<Vec<String>>) {
    let headers = vec!["类别", "科目编码", "科目名称", "金额", "期间"];
    let mut rows: Vec<Vec<String>> = Vec::new();
    for item in &stmt.revenues {
        rows.push(vec![
            "收入".to_string(),
            item.account_code.clone(),
            item.account_name.clone(),
            amount(Some(item.amount)),
            stmt.period.clone(),
        ]);
    }
    for item in &stmt.expenses {
        rows.push(vec![
            "费用".to_string(),
            item.account_code.clone(),
            item.account_name.clone(),
            amount(Some(item.amount)),
            stmt.period.clone(),
        ]);
    }
    for (name, value) in [
        ("收入合计", stmt.total_revenue),
        ("费用合计", stmt.total_expense),
        ("净利润", stmt.net_income),
    ] {
        rows.push(vec![
            "合计".to_string(),
            String::new(),
            name.to_string(),
            amount(Some(value)),
            stmt.period.clone(),
        ]);
    }
    (headers, rows)
}

/// 导出格式校验：只接受 csv（缺省视为 csv）。
///
/// 返回 `Err(说明)` 时调用方应回 400；不静默降级到 csv，避免用户点 xlsx 拿到 csv。
pub fn ensure_csv_only(format: Option<&str>) -> Result<(), String> {
    match format.map(|f| f.trim().to_ascii_lowercase()) {
        Some(f) if !f.is_empty() && f != "csv" => Err(format!(
            "导出格式 {f} 暂不支持：当前契约是 CSV 流直出（Excel/PDF 需模板与文件存储方案，另行立项）"
        )),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::header;

    #[test]
    fn csv_has_bom_and_escapes_special_chars() {
        let csv = to_csv(
            &["科目名称", "金额"],
            &[vec!["应收账款, 合计".to_string(), "12.00".to_string()]],
        );
        assert!(csv.starts_with('\u{feff}'), "CSV 必须以 UTF-8 BOM 开头");
        assert!(
            csv.contains("\"应收账款, 合计\""),
            "含逗号的字段必须加引号，实际: {csv}"
        );
        assert!(csv.contains("12.00"));
    }

    #[test]
    fn attachment_sets_content_type_and_disposition() {
        let response = csv_attachment("balance_sheet_1_202612.csv", "a,b\n1,2\n".to_string());
        let headers = response.headers();
        assert_eq!(
            headers.get(header::CONTENT_TYPE).unwrap(),
            "text/csv; charset=utf-8"
        );
        assert!(headers
            .get(header::CONTENT_DISPOSITION)
            .unwrap()
            .to_str()
            .unwrap()
            .contains("attachment; filename=\"balance_sheet_1_202612.csv\""));
    }

    #[test]
    fn format_gate_rejects_excel_but_allows_csv_and_empty() {
        assert!(ensure_csv_only(None).is_ok());
        assert!(ensure_csv_only(Some("")).is_ok());
        assert!(ensure_csv_only(Some("CSV")).is_ok());
        assert!(ensure_csv_only(Some("xlsx")).is_err());
    }

    #[test]
    fn safe_filename_strips_path_separators() {
        assert_eq!(safe_filename("a/b:c", "csv"), "a_b_c.csv");
    }
}
