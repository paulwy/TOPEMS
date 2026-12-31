use chrono::Utc;
use topems_shared_core::TopemsError;
use uuid::Uuid;

use crate::models::{CreateEmployeeRequest, Employee, EmployeeStats, UpdateEmployeeRequest};
use crate::shared::enums::{is_valid_employee_status, is_valid_employment_type};
use crate::shared::grade::is_valid_employee_number;
use crate::shared::grade_dict::GradeCatalog;
use topems_shared_auth::security::encryption::FieldEncryptionService;
use topems_shared_core::response::{ApiResponse, ListResponse};

/// 员工列表排序字段白名单：请求参数 → SQL 表达式（带表别名）。
///
/// `ORDER BY` 不能用绑定参数，只能拼串；因此这里必须是「参数命中固定表才取常量」
/// 的白名单而不是把参数原样拼接。不在白名单内的值（含 `sort_by` 缺省、拼注语句）
/// 一律回退到工号，既满足默认口径，也不留注入面。
fn employee_sort_column(sort_by: Option<&str>) -> &'static str {
    match sort_by.map(str::trim) {
        Some("name") => "e.name",
        Some("hire_date") => "e.hire_date",
        Some("monthly_salary") => "e.monthly_salary",
        Some("status") => "e.status",
        Some("created_at") => "e.created_at",
        _ => "e.employee_number",
    }
}

/// 排序方向白名单；除 `desc`（忽略大小写）外一律升序。
fn employee_sort_direction(sort_order: Option<&str>) -> &'static str {
    match sort_order
        .map(str::trim)
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("desc") => "DESC",
        _ => "ASC",
    }
}

pub struct EmployeeService {
    encryption: FieldEncryptionService,
    tenant_id: Uuid,
    /// 请求语言 SQL 值（`"zh"` / `"en"`），用于 `e.name` 的双语 CASE 切换。
    locale: &'static str,
}

impl EmployeeService {
    pub fn new(encryption: FieldEncryptionService, tenant_id: Uuid, locale: &'static str) -> Self {
        Self {
            encryption,
            tenant_id,
            locale,
        }
    }

    /// 查询一律走调用方传入的请求事务（`RlsTxnCell`），保证 RLS 租户上下文生效。
    ///
    /// 排序：`sort_by` / `sort_order` 只接受 [`employee_sort_column`] 白名单内的列，
    /// 缺省（前端不传）按工号升序——员工管理列表的默认口径是「工号排序」，
    /// 不是插入顺序；`e.id` 作为末位 tie-break，保证翻页时同一工号不会跨页漂移。
    #[allow(clippy::too_many_arguments)]
    pub async fn list_employees(
        &self,
        conn: &mut sqlx::PgConnection,
        page: i64,
        page_size: i64,
        search: Option<String>,
        status: Option<String>,
        department_id: Option<Uuid>,
        org_id: Option<Uuid>,
        sort_by: Option<String>,
        sort_order: Option<String>,
    ) -> ApiResponse<ListResponse<Employee>> {
        let offset = (page - 1) * page_size;
        let search_pattern = search.map(|s| format!("%{}%", s));
        let order_by = format!(
            "ORDER BY {} {} NULLS LAST, e.id ASC",
            employee_sort_column(sort_by.as_deref()),
            employee_sort_direction(sort_order.as_deref()),
        );

        // ORDER BY 无法用绑定参数，只能拼串；拼进来的两段都来自上面两张白名单表的
        // 常量，不含请求原文，因此这里用 AssertSqlSafe 显式声明已审计（仓库既有写法）。
        let employees = sqlx::query_as::<_, Employee>(sqlx::AssertSqlSafe(format!(
            r#"
            SELECT e.id, e.tenant_id, e.org_id, e.department_id, e.position_id,
                   e.employee_number,
                   CASE WHEN $8 = 'en' THEN COALESCE(e.name_en, e.name) ELSE e.name END AS name,
                   e.gender, e.hire_date, e.email, e.phone,
                   e.id_card_number, e.address,
                   e.birth_date, e.regular_date, e.probation_period,
                   e.position, e.joblevel, e.work_location, e.report_to_name,
                   e.education, e.emergency_contact_name, e.emergency_contact_phone,
                   e.emergency_relation, e.hukou_location, e.remark, e.employee_type, e.user_id,
                   e.status, e.created_at, e.updated_at, e.monthly_salary,
                   d.name as department_name
            FROM hrm.employees e
            LEFT JOIN hrm.departments d ON e.department_id = d.id
            WHERE e.deleted_at IS NULL
              AND ($5::uuid = '00000000-0000-0000-0000-000000000000' OR e.tenant_id = $5::uuid)
              AND ($1::text IS NULL OR e.name ILIKE $1 OR e.employee_number ILIKE $1 OR e.position ILIKE $1)
              AND ($2::text IS NULL OR e.status = $2)
              AND ($3::uuid IS NULL OR e.department_id = $3)
              AND ($4::uuid IS NULL OR e.org_id = $4)
            {order_by}
            LIMIT $6 OFFSET $7
            "#
        )))
        .bind(&search_pattern)
        .bind(&status)
        .bind(department_id)
        .bind(org_id)
        .bind(self.tenant_id)
        .bind(page_size)
        .bind(offset)
        .bind(self.locale)
        .fetch_all(&mut *conn)
        .await;

        match employees {
            Ok(mut employees) => {
                let total = match sqlx::query_scalar::<_, i64>(
                    r#"
                    SELECT COUNT(*) FROM hrm.employees AS e
                    WHERE deleted_at IS NULL AND ($5::uuid = '00000000-0000-0000-0000-000000000000' OR e.tenant_id = $5::uuid)
                      AND ($1::text IS NULL OR e.name ILIKE $1 OR e.employee_number ILIKE $1 OR e.position ILIKE $1)
                      AND ($2::text IS NULL OR e.status = $2)
                      AND ($3::uuid IS NULL OR e.department_id = $3)
                      AND ($4::uuid IS NULL OR e.org_id = $4)
                    "#,
                )
                .bind(&search_pattern)
                .bind(&status)
                .bind(department_id)
                .bind(org_id)
                .bind(self.tenant_id)
                .fetch_one(&mut *conn)
                .await
        {
            Ok(v) => v,
            Err(e) => {
                tracing::error!("获取员工列表失败: {}", e);
                return ApiResponse::server_error("获取员工列表失败");
            }
        };

                for emp in employees.iter_mut() {
                    if let Err(e) = emp.decrypt_fields(&self.encryption) {
                        tracing::warn!(employee_id = %emp.id, "员工敏感字段解密部分失败: {}", e);
                    }
                }

                ApiResponse::success(
                    ListResponse::with_pagination(employees, total, page, page_size),
                    "获取员工列表成功",
                )
            }
            Err(e) => {
                tracing::error!("获取员工列表失败: {}", e);
                ApiResponse::from(TopemsError::Internal("获取员工列表失败".to_string()))
            }
        }
    }

    /// 当前租户的员工聚合统计：总人数、各状态人数、未离职员工月度薪资合计。
    ///
    /// 统计走服务端，避免前端只能统计当前分页导致卡片和 Tab 数字失真。
    pub async fn employee_stats(
        &self,
        conn: &mut sqlx::PgConnection,
    ) -> ApiResponse<EmployeeStats> {
        let result = sqlx::query_as::<_, EmployeeStats>(
            r#"
            SELECT COUNT(*)::bigint AS total,
                   COUNT(*) FILTER (WHERE status = 'active')::bigint AS active,
                   COUNT(*) FILTER (WHERE status = 'probation')::bigint AS probation,
                   COUNT(*) FILTER (WHERE status = 'resigned')::bigint AS resigned,
                   COALESCE(
                       SUM(monthly_salary) FILTER (WHERE status <> 'resigned'),
                       0
                   )::numeric AS monthly_salary_total
            FROM hrm.employees
            WHERE deleted_at IS NULL
              AND ($1::uuid = '00000000-0000-0000-0000-000000000000' OR tenant_id = $1::uuid)
            "#,
        )
        .bind(self.tenant_id)
        .fetch_one(&mut *conn)
        .await;

        match result {
            Ok(stats) => ApiResponse::success(stats, "获取员工统计成功"),
            Err(e) => {
                tracing::error!("获取员工统计失败: {}", e);
                ApiResponse::from(TopemsError::Internal("获取员工统计失败".to_string()))
            }
        }
    }

    pub async fn get_employee(
        &self,
        conn: &mut sqlx::PgConnection,
        id: &Uuid,
    ) -> ApiResponse<Employee> {
        let result = sqlx::query_as::<_, Employee>(
            r#"
            SELECT e.id, e.tenant_id, e.org_id, e.department_id, e.position_id,
                   e.employee_number,
                   CASE WHEN $3 = 'en' THEN COALESCE(e.name_en, e.name) ELSE e.name END AS name,
                   e.gender, e.hire_date, e.email, e.phone,
                   e.id_card_number, e.address,
                   e.birth_date, e.regular_date, e.probation_period,
                   e.position, e.joblevel, e.work_location, e.report_to_name,
                   e.education, e.emergency_contact_name, e.emergency_contact_phone,
                   e.emergency_relation, e.hukou_location, e.remark, e.employee_type, e.user_id,
                   e.status, e.created_at, e.updated_at, e.monthly_salary,
                   d.name as department_name
            FROM hrm.employees e
            LEFT JOIN hrm.departments d ON e.department_id = d.id
            WHERE e.id = $1 AND e.deleted_at IS NULL
              AND ($2::uuid = '00000000-0000-0000-0000-000000000000' OR e.tenant_id = $2::uuid)
            "#,
        )
        .bind(id)
        .bind(self.tenant_id)
        .bind(self.locale)
        .fetch_optional(&mut *conn)
        .await;

        match result {
            Ok(Some(mut employee)) => {
                if let Err(e) = employee.decrypt_fields(&self.encryption) {
                    tracing::error!(employee_id = %employee.id, "员工敏感字段解密失败: {}", e);
                    return ApiResponse::from(TopemsError::Internal(
                        "获取员工失败：敏感字段解密失败".to_string(),
                    ));
                }
                ApiResponse::success(employee, "获取员工成功")
            }
            Ok(None) => ApiResponse::from(TopemsError::ResourceNotFound("员工不存在".to_string())),
            Err(e) => {
                tracing::error!("获取员工失败: {}", e);
                ApiResponse::from(TopemsError::Internal("获取员工失败".to_string()))
            }
        }
    }

    pub async fn create_employee(
        &self,
        conn: &mut sqlx::PgConnection,
        req: CreateEmployeeRequest,
        grades: &GradeCatalog,
    ) -> ApiResponse<Employee> {
        if req.name.is_empty() {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "员工姓名不能为空".to_string(),
            ));
        }

        if req.employee_number.is_empty() {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "员工编号不能为空".to_string(),
            ));
        }

        if !is_valid_employee_number(&req.employee_number) {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "员工编号格式不合法，须为 EMP 加 3~6 位数字，或带租户前缀（如 QA26-EMP-014）"
                    .to_string(),
            ));
        }

        if let Some(grade) = req
            .joblevel
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            // 档位合法性以字典 `employee_grade` 为准（字典未播种时由内置码表兜底）
            if !grades.contains(grade) {
                return ApiResponse::from(TopemsError::ValidationFailed(
                    grades.validation_message(),
                ));
            }
        }

        if let Some(et) = req
            .employee_type
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            if !is_valid_employment_type(et) {
                return ApiResponse::from(TopemsError::ValidationFailed(
                    "用工类型不合法，须为 full-time / part-time / contractor / intern".to_string(),
                ));
            }
        }

        let exists = match sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS(SELECT 1 FROM hrm.employees WHERE deleted_at IS NULL AND employee_number = $1 AND tenant_id = $2)",
        )
        .bind(&req.employee_number)
        .bind(self.tenant_id)
        .fetch_one(&mut *conn)
        .await
        {
            Ok(v) => v,
            Err(e) => {
                tracing::error!("员工编号唯一性校验失败: {}", e);
                return ApiResponse::server_error("员工编号唯一性校验失败");
            }
        };

        if exists {
            return ApiResponse::from(TopemsError::ResourceAlreadyExists(
                "员工编号已存在".to_string(),
            ));
        }

        let id = Uuid::new_v4();
        let now = Utc::now();
        let new_salary = req.salary;

        let encrypted_phone = match &req.phone {
            Some(p) if !p.is_empty() => {
                Some(self.encryption.encrypt_to_string(p).unwrap_or_else(|e| {
                    tracing::warn!("手机号加密失败: {}", e);
                    p.clone()
                }))
            }
            Some(p) => Some(p.clone()),
            None => None,
        };

        let encrypted_email = match &req.email {
            Some(e) if !e.is_empty() => {
                Some(self.encryption.encrypt_to_string(e).unwrap_or_else(|err| {
                    tracing::warn!("邮箱加密失败: {}", err);
                    e.clone()
                }))
            }
            Some(e) => Some(e.clone()),
            None => None,
        };

        let encrypted_id_card = match &req.id_card_number {
            Some(idc) if !idc.is_empty() => {
                Some(self.encryption.encrypt_to_string(idc).unwrap_or_else(|e| {
                    tracing::warn!("身份证号加密失败: {}", e);
                    idc.clone()
                }))
            }
            Some(idc) => Some(idc.clone()),
            None => None,
        };

        let encrypted_address = match &req.address {
            Some(a) if !a.is_empty() => {
                Some(self.encryption.encrypt_to_string(a).unwrap_or_else(|e| {
                    tracing::warn!("地址加密失败: {}", e);
                    a.clone()
                }))
            }
            Some(a) => Some(a.clone()),
            None => None,
        };

        let org_id = match req.org_id {
            Some(id) => id,
            None => match sqlx::query_scalar::<_, Uuid>(
                "SELECT id FROM hrm.companies WHERE tenant_id = $1 AND deleted_at IS NULL ORDER BY created_at ASC LIMIT 1",
            )
            .bind(self.tenant_id)
            .fetch_optional(&mut *conn)
            .await
            {
                Ok(Some(id)) => id,
                Ok(None) => {
                    return ApiResponse::from(TopemsError::ValidationFailed(
                        "租户未配置公司，无法创建员工".to_string(),
                    ))
                }
                Err(e) => {
                    tracing::error!("查询租户默认公司失败: {}", e);
                    return ApiResponse::from(TopemsError::Internal(
                        "查询租户默认公司失败".to_string(),
                    ));
                }
            },
        };

        let result = sqlx::query_as::<_, Employee>(
            r#"
            INSERT INTO hrm.employees (
                id, tenant_id, org_id, department_id, position_id,
                employee_number, name, gender, hire_date, email, phone,
                id_card_number, address,
                birth_date, regular_date, probation_period, position, joblevel,
                work_location, report_to_name, education,
                emergency_contact_name, emergency_contact_phone, emergency_relation,
                hukou_location, remark, employee_type, user_id,
                status, created_at, updated_at, name_en
            ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13,
                      $14, $15, $16, $17, $18, $19, $20, $21, $22, $23, $24, $25, $26, $27, $28,
                      'active', $29, $30, $31)
            RETURNING id, tenant_id, org_id, department_id, position_id,
                      employee_number,
                      CASE WHEN $32 = 'en' THEN COALESCE(name_en, name) ELSE name END AS name,
                      gender, hire_date, email, phone,
                      id_card_number, address,
                      birth_date, regular_date, probation_period, position, joblevel,
                      work_location, report_to_name, education,
                      emergency_contact_name, emergency_contact_phone, emergency_relation,
                      hukou_location, remark, employee_type, user_id,
                      status, created_at, updated_at, monthly_salary
            "#,
        )
        .bind(id)
        .bind(self.tenant_id)
        .bind(org_id)
        .bind(req.department_id)
        .bind(req.position_id)
        .bind(&req.employee_number)
        .bind(&req.name)
        .bind(&req.gender)
        .bind(req.hire_date)
        .bind(&encrypted_email)
        .bind(&encrypted_phone)
        .bind(&encrypted_id_card)
        .bind(&encrypted_address)
        .bind(req.birth_date)
        .bind(req.regular_date)
        .bind(req.probation_period)
        .bind(&req.position)
        .bind(&req.joblevel)
        .bind(&req.work_location)
        .bind(&req.report_to_name)
        .bind(&req.education)
        .bind(&req.emergency_contact)
        .bind(&req.emergency_phone)
        .bind(&req.emergency_relation)
        .bind(&req.hukou_location)
        .bind(&req.remark)
        .bind(&req.employee_type)
        .bind(req.user_id)
        .bind(now)
        .bind(now)
        .bind(&req.name_en)
        .bind(self.locale)
        .fetch_one(&mut *conn)
        .await;

        match result {
            Ok(mut employee) => {
                if let Some(salary) = new_salary {
                    if let Err(e) = sqlx::query(
                        "UPDATE hrm.employees SET monthly_salary = $3 WHERE id = $1 AND tenant_id = $2",
                    )
                    .bind(id)
                    .bind(self.tenant_id)
                    .bind(salary)
                    .execute(&mut *conn)
                    .await
                    {
                        tracing::error!("保存员工薪资失败: {}", e);
                        return ApiResponse::from(TopemsError::Internal("保存员工薪资失败".to_string()));
                    }
                    employee.salary = Some(salary);
                }
                if let Err(e) = employee.decrypt_fields(&self.encryption) {
                    tracing::warn!(employee_id = %employee.id, "员工创建后解密敏感字段失败: {}", e);
                }
                ApiResponse::success(employee, "员工创建成功")
            }
            Err(e) => {
                tracing::error!("创建员工失败: {}", e);
                ApiResponse::from(TopemsError::Internal("员工创建失败".to_string()))
            }
        }
    }

    pub async fn update_employee(
        &self,
        id: &Uuid,
        req: UpdateEmployeeRequest,
        conn: &mut sqlx::PgConnection,
        grades: &GradeCatalog,
    ) -> ApiResponse<Employee> {
        let existing = sqlx::query_as::<_, Employee>(
            r#"
            SELECT e.id, e.tenant_id, e.org_id, e.department_id, e.position_id,
                   e.employee_number, e.name, e.gender, e.hire_date, e.email, e.phone,
                   e.id_card_number, e.address,
                   e.birth_date, e.regular_date, e.probation_period,
                   e.position, e.joblevel, e.work_location, e.report_to_name,
                   e.education, e.emergency_contact_name, e.emergency_contact_phone,
                   e.emergency_relation, e.hukou_location, e.remark, e.employee_type, e.user_id,
                   e.status, e.created_at, e.updated_at, e.monthly_salary,
                   d.name as department_name
            FROM hrm.employees e
            LEFT JOIN hrm.departments d ON e.department_id = d.id
            WHERE e.id = $1 AND e.tenant_id = $2 AND e.deleted_at IS NULL
            "#,
        )
        .bind(id)
        .bind(self.tenant_id)
        .fetch_optional(&mut *conn)
        .await;

        let mut existing = match existing {
            Ok(Some(e)) => e,
            Ok(None) => {
                return ApiResponse::from(TopemsError::ResourceNotFound("员工不存在".to_string()))
            }
            Err(_) => return ApiResponse::from(TopemsError::Internal("查询员工失败".to_string())),
        };

        if let Err(e) = existing.decrypt_fields(&self.encryption) {
            tracing::warn!(employee_id = %existing.id, "更新前读取员工敏感字段解密失败: {}", e);
        }

        let org_id = req.org_id.or(existing.org_id);
        let department_id = req.department_id.or(existing.department_id);
        let position_id = req.position_id.or(existing.position_id);
        let name = req.name.unwrap_or(existing.name);
        let gender = req.gender.or(existing.gender);
        let hire_date = req.hire_date.or(existing.hire_date);
        let status = req.status.clone().unwrap_or(existing.status.clone());
        let now = Utc::now();

        let new_email = req.email.or(existing.email.clone());
        let new_phone = req.phone.or(existing.phone.clone());
        let new_id_card = req.id_card_number.or(existing.id_card_number.clone());
        let new_address = req.address.or(existing.address.clone());

        let birth_date = req.birth_date.or(existing.birth_date);
        let regular_date = req.regular_date.or(existing.regular_date);
        let probation_period = req.probation_period.or(existing.probation_period);
        let position_title = req.position.or(existing.position);
        let joblevel = req.joblevel.clone().or(existing.joblevel);
        let work_location = req.work_location.or(existing.work_location);
        let report_to_name = req.report_to_name.or(existing.report_to_name);
        let education = req.education.or(existing.education);
        let emergency_contact = req.emergency_contact.or(existing.emergency_contact);
        let emergency_phone = req.emergency_phone.or(existing.emergency_phone);
        let emergency_relation = req.emergency_relation.or(existing.emergency_relation);
        let hukou_location = req.hukou_location.or(existing.hukou_location);
        let remark = req.remark.or(existing.remark);
        let employee_type = req.employee_type.clone().or(existing.employee_type);
        let user_id = req.user_id.or(existing.user_id);

        if let Some(grade) = req
            .joblevel
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            // 档位合法性以字典 `employee_grade` 为准（字典未播种时由内置码表兜底）
            if !grades.contains(grade) {
                return ApiResponse::from(TopemsError::ValidationFailed(
                    grades.validation_message(),
                ));
            }
        }

        if let Some(et) = req
            .employee_type
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            if !is_valid_employment_type(et) {
                return ApiResponse::from(TopemsError::ValidationFailed(
                    "用工类型不合法，须为 full-time / part-time / contractor / intern".to_string(),
                ));
            }
        }

        if let Some(st) = req
            .status
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            if !is_valid_employee_status(st) {
                return ApiResponse::from(TopemsError::ValidationFailed(
                    "员工状态不合法，须为 active / probation / resigned".to_string(),
                ));
            }
        }

        let encrypted_email = match &new_email {
            Some(e) if !e.is_empty() => {
                Some(self.encryption.encrypt_to_string(e).unwrap_or_else(|err| {
                    tracing::warn!("邮箱加密失败: {}", err);
                    e.clone()
                }))
            }
            _ => new_email.clone(),
        };

        let encrypted_phone = match &new_phone {
            Some(p) if !p.is_empty() => {
                Some(self.encryption.encrypt_to_string(p).unwrap_or_else(|e| {
                    tracing::warn!("手机号加密失败: {}", e);
                    p.clone()
                }))
            }
            _ => new_phone.clone(),
        };

        let encrypted_id_card = match &new_id_card {
            Some(idc) if !idc.is_empty() => {
                Some(self.encryption.encrypt_to_string(idc).unwrap_or_else(|e| {
                    tracing::warn!("身份证号加密失败: {}", e);
                    idc.clone()
                }))
            }
            _ => new_id_card.clone(),
        };

        let encrypted_address = match &new_address {
            Some(a) if !a.is_empty() => {
                Some(self.encryption.encrypt_to_string(a).unwrap_or_else(|e| {
                    tracing::warn!("地址加密失败: {}", e);
                    a.clone()
                }))
            }
            _ => new_address.clone(),
        };

        let result = sqlx::query_as::<_, Employee>(
            r#"
            UPDATE hrm.employees SET
                org_id = $3, department_id = $4, position_id = $5,
                name = $6, gender = $7, hire_date = $8, email = $9, phone = $10,
                id_card_number = $11, address = $12,
                birth_date = $13, regular_date = $14, probation_period = $15,
                position = $16, joblevel = $17, work_location = $18, report_to_name = $19,
                education = $20, emergency_contact_name = $21, emergency_contact_phone = $22,
                emergency_relation = $23, hukou_location = $24, remark = $25,
                employee_type = $26, user_id = $27,
                status = $28, updated_at = $29,
                name_en = COALESCE($30, name_en)
            WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL
            RETURNING id, tenant_id, org_id, department_id, position_id,
                      employee_number,
                      CASE WHEN $31 = 'en' THEN COALESCE(name_en, name) ELSE name END AS name,
                      gender, hire_date, email, phone,
                      id_card_number, address,
                      birth_date, regular_date, probation_period, position, joblevel,
                      work_location, report_to_name, education,
                      emergency_contact_name, emergency_contact_phone, emergency_relation,
                      hukou_location, remark, employee_type, user_id,
                      status, created_at, updated_at
            "#,
        )
        .bind(id)
        .bind(self.tenant_id)
        .bind(org_id)
        .bind(department_id)
        .bind(position_id)
        .bind(&name)
        .bind(&gender)
        .bind(hire_date)
        .bind(&encrypted_email)
        .bind(&encrypted_phone)
        .bind(&encrypted_id_card)
        .bind(&encrypted_address)
        .bind(birth_date)
        .bind(regular_date)
        .bind(probation_period)
        .bind(&position_title)
        .bind(&joblevel)
        .bind(&work_location)
        .bind(&report_to_name)
        .bind(&education)
        .bind(&emergency_contact)
        .bind(&emergency_phone)
        .bind(&emergency_relation)
        .bind(&hukou_location)
        .bind(&remark)
        .bind(&employee_type)
        .bind(user_id)
        .bind(&status)
        .bind(now)
        .bind(&req.name_en)
        .bind(self.locale)
        .fetch_one(&mut *conn)
        .await;

        match result {
            Ok(mut employee) => {
                if let Some(salary) = req.salary {
                    if let Err(e) = sqlx::query(
                        "UPDATE hrm.employees SET monthly_salary = $3 WHERE id = $1 AND tenant_id = $2",
                    )
                    .bind(id)
                    .bind(self.tenant_id)
                    .bind(salary)
                    .execute(&mut *conn)
                    .await
                    {
                        tracing::error!("保存员工薪资失败: {}", e);
                        return ApiResponse::from(TopemsError::Internal("保存员工薪资失败".to_string()));
                    }
                    employee.salary = Some(salary);
                }
                if let Err(e) = employee.decrypt_fields(&self.encryption) {
                    tracing::warn!(employee_id = %employee.id, "员工更新后解密敏感字段失败: {}", e);
                }
                ApiResponse::success(employee, "员工更新成功")
            }
            Err(e) => {
                tracing::error!("更新员工失败: {}", e);
                ApiResponse::from(TopemsError::Internal("员工更新失败".to_string()))
            }
        }
    }

    pub async fn delete_employee(
        &self,
        id: &Uuid,
        conn: &mut sqlx::PgConnection,
    ) -> ApiResponse<String> {
        let result = sqlx::query(
            "UPDATE hrm.employees SET deleted_at = NOW() WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL",
        )
        .bind(id)
        .bind(self.tenant_id)
        .execute(&mut *conn)
        .await;

        match result {
            Ok(r) if r.rows_affected() > 0 => ApiResponse::success("".to_string(), "员工删除成功"),
            Ok(_) => ApiResponse::from(TopemsError::ResourceNotFound("员工不存在".to_string())),
            Err(e) => {
                tracing::error!("删除员工失败: {}", e);
                ApiResponse::from(TopemsError::Internal("员工删除失败".to_string()))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{employee_sort_column, employee_sort_direction};

    #[test]
    fn default_sort_is_employee_number_asc() {
        assert_eq!(employee_sort_column(None), "e.employee_number");
        assert_eq!(employee_sort_direction(None), "ASC");
    }

    #[test]
    fn whitelisted_sort_columns_are_used() {
        assert_eq!(employee_sort_column(Some("hire_date")), "e.hire_date");
        assert_eq!(
            employee_sort_column(Some("monthly_salary")),
            "e.monthly_salary"
        );
        assert_eq!(employee_sort_column(Some("name")), "e.name");
        assert_eq!(employee_sort_direction(Some("desc")), "DESC");
        assert_eq!(employee_sort_direction(Some("DESC")), "DESC");
    }

    #[test]
    fn unknown_sort_values_fall_back() {
        // 列名注入、未知列、空串都必须落到工号
        for bad in [
            "e.id; DROP TABLE hrm.employees",
            "employee_number--",
            "",
            " ",
        ] {
            assert_eq!(employee_sort_column(Some(bad)), "e.employee_number");
        }
        // 方向只认 desc，其余（含注入片段）回退升序
        for bad in ["asc", "", "desc; DROP", "1 DESC"] {
            assert_eq!(employee_sort_direction(Some(bad)), "ASC");
        }
    }
}
