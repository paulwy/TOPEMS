//! 员工职级档位字典（`public.core_dict_types.code = 'employee_grade'`）。
//!
//! 职级档位此前写死在 [`super::grade::GRADES`] 常量里，产品侧无法增补档位。
//! 现改为**字典为权威源、内置码表为兜底**：
//!
//! | 数据来源 | 读取方式 | 用途 |
//! |----------|----------|------|
//! | 平台行（`tenant_id = PLATFORM_TENANT_ID`） | `Db::scope_read_platform()` + 显式平台谓词 | 系统预置档位（P5–P8 / M1–M2），全租户共享 |
//! | 租户行（本租户） | 请求事务（`RlsTxnCell`）内的租户作用域 | 租户增补/覆盖档位（同 code 覆盖平台行） |
//! | 内置常量 | 无 IO | 字典类型未播种（老环境）时的兜底，保证员工建档不被卡死 |
//!
//! 平台行与租户行的合并规则：同 `code` 以租户行为准；其余按 `sort_order, code` 升序。
//!
//! 为什么平台行走 `scope_read_platform`：`public.core_dict_*` 在
//! `20261117120000_platform_corpus_null_to_nil` 中已删除 `rls_global_read` 宽松策略，
//! 平台语料只能经系统只读通道 + 显式平台谓词读取（与 master-data 字典列表同口径）。

use sqlx::PgConnection;
use topems_shared_core::TopemsError;
use topems_shared_db::scope::{Db, PLATFORM_TENANT_ID};
use uuid::Uuid;

use super::grade::{grade_default_name, GRADES};

/// 员工职级档位字典类型 code（字典管理页按此 code 维护）。
pub const GRADE_DICT_TYPE_CODE: &str = "employee_grade";

/// 一个职级档位选项。
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, utoipa::ToSchema)]
pub struct GradeOption {
    /// 档位码（落库值，如 `P6`）
    pub code: String,
    /// 档位名称（展示值，如「专业6级」）
    pub name: String,
    /// 排序号
    pub sort_order: i32,
}

/// 职级档位目录（字典合并结果 + 内置兜底）。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GradeCatalog {
    options: Vec<GradeOption>,
}

#[derive(Debug, sqlx::FromRow)]
struct PlatformGradeRow {
    type_id: Uuid,
    code: String,
    name: String,
    sort_order: i32,
}

#[derive(Debug, sqlx::FromRow)]
struct GradeRow {
    code: String,
    name: String,
    sort_order: i32,
}

impl GradeCatalog {
    /// 由平台行与租户行合并出目录；为空时回落到内置码表。
    pub fn merge(platform: Vec<GradeOption>, tenant: Vec<GradeOption>) -> Self {
        let mut options = platform;
        for row in tenant {
            match options.iter_mut().find(|it| it.code == row.code) {
                // 同 code：租户行覆盖平台行（租户可改名/改排序）
                Some(slot) => *slot = row,
                None => options.push(row),
            }
        }
        options.sort_by(|a, b| {
            a.sort_order
                .cmp(&b.sort_order)
                .then_with(|| a.code.cmp(&b.code))
        });
        if options.is_empty() {
            return Self::builtin();
        }
        Self { options }
    }

    /// 内置兜底码表（字典类型未播种时的行为，与改造前完全一致）。
    pub fn builtin() -> Self {
        let options = GRADES
            .iter()
            .enumerate()
            .map(|(idx, code)| GradeOption {
                code: (*code).to_string(),
                name: grade_default_name(code)
                    .map(str::to_string)
                    .unwrap_or_else(|| (*code).to_string()),
                sort_order: i32::try_from(idx + 1).unwrap_or(i32::MAX),
            })
            .collect();
        Self { options }
    }

    pub fn options(&self) -> &[GradeOption] {
        &self.options
    }

    pub fn is_empty(&self) -> bool {
        self.options.is_empty()
    }

    /// 档位码是否在目录内（忽略首尾空白）。
    pub fn contains(&self, code: &str) -> bool {
        let code = code.trim();
        self.options.iter().any(|it| it.code == code)
    }

    /// 校验失败时的提示文案：列出当前可用档位码。
    pub fn validation_message(&self) -> String {
        let codes: Vec<&str> = self.options.iter().map(|it| it.code.as_str()).collect();
        format!(
            "职级档位不合法，须为字典 {} 中的档位：{}",
            GRADE_DICT_TYPE_CODE,
            codes.join(" / ")
        )
    }
}

/// 平台档位查询结果：`(平台字典类型 id, 平台档位列表)`。
pub type PlatformGrades = (Option<Uuid>, Vec<GradeOption>);

/// 读平台预置档位（系统只读通道 + 显式平台谓词）。
///
/// 返回 `(平台字典类型 id, 档位列表)`；字典类型未播种时返回 `(None, 空)`，
/// 由调用方按内置码表兜底。平台类型 id 供租户行补齐查询使用——租户可在平台
/// 类型下追加条目（`dict_type_id` 指向平台类型，`tenant_id` 是本租户）。
pub async fn load_platform_options(
    db: &Db,
) -> Result<(Option<Uuid>, Vec<GradeOption>), TopemsError> {
    let mut scope = db
        .scope_read_platform()
        .await
        .map_err(|e| TopemsError::Internal(format!("建立平台字典只读作用域失败: {e}")))?;

    let sql = "SELECT t.id AS type_id, i.code, i.name, i.sort_order \
               FROM public.core_dict_items i \
               JOIN public.core_dict_types t ON t.id = i.dict_type_id \
               WHERE t.code = $1 AND t.tenant_id = $2 AND t.deleted_at IS NULL \
                 AND i.tenant_id = $2 AND i.deleted_at IS NULL AND i.status = 'active' \
               ORDER BY i.sort_order ASC, i.code ASC";

    let result = sqlx::query_as::<_, PlatformGradeRow>(sql)
        .bind(GRADE_DICT_TYPE_CODE)
        .bind(PLATFORM_TENANT_ID)
        .fetch_all(&mut scope)
        .await;
    let _ = scope.rollback().await;

    let rows =
        result.map_err(|e| TopemsError::Internal(format!("读取平台职级档位字典失败: {e}")))?;

    let type_id = rows.first().map(|r| r.type_id);
    let options = rows
        .into_iter()
        .map(|r| GradeOption {
            code: r.code,
            name: r.name,
            sort_order: r.sort_order,
        })
        .collect();
    Ok((type_id, options))
}

/// 读本租户档位（请求事务内的租户作用域）。
///
/// 覆盖两类租户行：租户自建的同 code 字典类型下的条目，以及租户在平台类型下
/// 追加的条目（`platform_type_id` 命中即可，避免因平台类型行不可见而漏读）。
pub async fn load_tenant_options(
    conn: &mut PgConnection,
    platform_type_id: Option<Uuid>,
) -> Result<Vec<GradeOption>, TopemsError> {
    let sql = "SELECT i.code, i.name, i.sort_order \
               FROM public.core_dict_items i \
               JOIN public.core_dict_types t ON t.id = i.dict_type_id \
               WHERE t.deleted_at IS NULL AND i.deleted_at IS NULL AND i.status = 'active' \
                 AND (t.code = $1 OR ($2::uuid IS NOT NULL AND i.dict_type_id = $2)) \
               ORDER BY i.sort_order ASC, i.code ASC";

    let rows = sqlx::query_as::<_, GradeRow>(sql)
        .bind(GRADE_DICT_TYPE_CODE)
        .bind(platform_type_id)
        .fetch_all(&mut *conn)
        .await
        .map_err(|e| TopemsError::Internal(format!("读取租户职级档位字典失败: {e}")))?;

    Ok(rows
        .into_iter()
        .map(|r| GradeOption {
            code: r.code,
            name: r.name,
            sort_order: r.sort_order,
        })
        .collect())
}

/// 合并平台档位与请求事务内的本租户档位，得到最终目录。
///
/// 调用方应先 `load_platform_options`（自有只读事务）再拿请求事务调用本函数，
/// 避免持着请求事务等待第二根连接。
pub async fn resolve_catalog(
    platform: PlatformGrades,
    conn: &mut PgConnection,
) -> Result<GradeCatalog, TopemsError> {
    let (platform_type_id, platform_options) = platform;
    let tenant_options = load_tenant_options(conn, platform_type_id).await?;
    Ok(GradeCatalog::merge(platform_options, tenant_options))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opt(code: &str, name: &str, sort_order: i32) -> GradeOption {
        GradeOption {
            code: code.to_string(),
            name: name.to_string(),
            sort_order,
        }
    }

    #[test]
    fn empty_sources_fall_back_to_builtin() {
        let catalog = GradeCatalog::merge(vec![], vec![]);
        assert_eq!(catalog.options().len(), GRADES.len());
        assert!(catalog.contains("P5"));
        assert!(catalog.contains("M2"));
        assert!(!catalog.contains("P9"));
    }

    #[test]
    fn platform_only_uses_dict_names() {
        let catalog =
            GradeCatalog::merge(vec![opt("P5", "初级专员", 1), opt("P6", "专员", 2)], vec![]);
        assert_eq!(catalog.options().len(), 2);
        assert!(catalog.contains("P6"));
        assert_eq!(catalog.options()[0].name, "初级专员");
    }

    #[test]
    fn tenant_row_overrides_platform_by_code() {
        let catalog = GradeCatalog::merge(
            vec![opt("P5", "平台名", 1), opt("P6", "平台专员", 2)],
            vec![opt("P5", "租户改名", 9)],
        );
        assert_eq!(catalog.options().len(), 2);
        let p5 = catalog
            .options()
            .iter()
            .find(|it| it.code == "P5")
            .expect("P5 应存在");
        assert_eq!(p5.name, "租户改名");
        assert_eq!(p5.sort_order, 9);
        // 排序按 sort_order：P6(2) 在前、P5(9) 在后
        assert_eq!(catalog.options()[0].code, "P6");
    }

    #[test]
    fn tenant_can_add_new_grade() {
        let catalog =
            GradeCatalog::merge(vec![opt("P5", "专业5级", 1)], vec![opt("P9", "专家", 7)]);
        assert_eq!(catalog.options().len(), 2);
        assert!(catalog.contains(" P9 "));
        assert!(catalog.validation_message().contains("P9"));
    }

    #[test]
    fn builtin_names_match_codes() {
        let catalog = GradeCatalog::builtin();
        let p6 = catalog
            .options()
            .iter()
            .find(|it| it.code == "P6")
            .expect("P6 应存在");
        assert_eq!(p6.name, "专业6级");
        let m1 = catalog
            .options()
            .iter()
            .find(|it| it.code == "M1")
            .expect("M1 应存在");
        assert_eq!(m1.name, "管理1级");
    }
}
