//! WMS（仓储管理）服务 API trait 定义

use super::super::error::ServiceClientResult;
use super::super::trait_api::TypedServiceClient;
use crate::define_service_api;

define_service_api!(
    WmsApi,
    "topems-wms",
    8041,
    Some("WMS_SERVICE_URL"),
    "/api/wms"
);

// ============ TypedServiceClient<WmsApi> 业务方法 ============

impl TypedServiceClient<WmsApi> {
    /// 列出仓库
    pub async fn list_warehouses(
        &self,
        page: i32,
        page_size: i32,
    ) -> ServiceClientResult<Vec<serde_json::Value>> {
        // WMS 返回 {code,data:{warehouses:[...]}}，必须按 ApiResponse 解包后取 warehouses，
        // 直接反序列化成 Vec 会 decode 失败（历史实现如此，导致代理永远拿不到仓库）。
        let path = format!("/warehouses?page={}&page_size={}", page, page_size);
        self.get_items(&self.build_path(&path)).await
    }

    /// 获取仓库
    pub async fn get_warehouse(&self, id: &str) -> ServiceClientResult<serde_json::Value> {
        let path = format!("/warehouses/{}", id);
        self.get(&self.build_path(&path)).await
    }

    /// 获取库存汇总
    pub async fn get_inventory_summary(&self) -> ServiceClientResult<serde_json::Value> {
        self.get(&self.build_path("/inventory/summary")).await
    }

    /// 列出入库单
    pub async fn list_inbound_orders(
        &self,
        page: i32,
        page_size: i32,
    ) -> ServiceClientResult<Vec<serde_json::Value>> {
        let path = format!("/inbound-orders?page={}&page_size={}", page, page_size);
        self.get_items(&self.build_path(&path)).await
    }

    /// 列出出库单
    pub async fn list_outbound_orders(
        &self,
        page: i32,
        page_size: i32,
    ) -> ServiceClientResult<Vec<serde_json::Value>> {
        let path = format!("/outbound-orders?page={}&page_size={}", page, page_size);
        self.get_items(&self.build_path(&path)).await
    }

    /// 更新库存
    pub async fn update_inventory(
        &self,
        material_id: &str,
        data: &serde_json::Value,
    ) -> ServiceClientResult<serde_json::Value> {
        let path = format!("/inventory/{}", material_id);
        self.put(&self.build_path(&path), data).await
    }

    /// 删除库存（DELETE /api/wms/inventory/{id}）
    pub async fn delete_inventory(&self, id: &str) -> ServiceClientResult<serde_json::Value> {
        let path = format!("/inventory/{}", id);
        self.delete(&self.build_path(&path)).await
    }

    /// 低库存列表（GET /api/wms/inventory/low-stock）
    pub async fn list_low_stock_inventory(&self) -> ServiceClientResult<serde_json::Value> {
        self.get(&self.build_path("/inventory/low-stock")).await
    }

    /// 列出库位
    pub async fn list_locations(
        &self,
        page: i32,
        page_size: i32,
    ) -> ServiceClientResult<Vec<serde_json::Value>> {
        let path = format!("/locations?page={}&page_size={}", page, page_size);
        self.get(&self.build_path(&path)).await
    }

    /// 列出调拨单
    pub async fn list_transfers(
        &self,
        page: i32,
        page_size: i32,
    ) -> ServiceClientResult<Vec<serde_json::Value>> {
        let path = format!("/transfers?page={}&page_size={}", page, page_size);
        self.get(&self.build_path(&path)).await
    }

    /// 列出盘点单（对齐 WMS 实际路由 /stock-takes）
    pub async fn list_stocktake(
        &self,
        page: i32,
        page_size: i32,
    ) -> ServiceClientResult<Vec<serde_json::Value>> {
        let path = format!("/stock-takes?page={}&page_size={}", page, page_size);
        self.get_items(&self.build_path(&path)).await
    }

    /// 创建库存移动记录
    pub async fn create_inventory_movement(
        &self,
        data: &serde_json::Value,
    ) -> ServiceClientResult<serde_json::Value> {
        let path = format!("/inventory-movements");
        self.post(&self.build_path(&path), data).await
    }

    /// 创建库存明细项（POST /inventory，透传上游 CreateInventoryItemRequest）
    pub async fn create_inventory(
        &self,
        data: &serde_json::Value,
    ) -> ServiceClientResult<serde_json::Value> {
        self.post(&self.build_path("/inventory"), data).await
    }

    /// 按单据引用列出库存移动记录
    pub async fn list_inventory_movements_by_ref(
        &self,
        ref_id: &str,
        ref_type: &str,
    ) -> ServiceClientResult<serde_json::Value> {
        let path = format!(
            "/inventory-movements?ref_id={}&ref_type={}",
            ref_id, ref_type
        );
        self.get(&self.build_path(&path)).await
    }

    /// 列出库存明细项
    pub async fn list_inventory_items(
        &self,
        page: i32,
        page_size: i32,
    ) -> ServiceClientResult<serde_json::Value> {
        let path = format!("/inventory?page={}&page_size={}", page, page_size);
        self.get(&self.build_path(&path)).await
    }

    /// 获取库存明细项
    pub async fn get_inventory_item(&self, id: &str) -> ServiceClientResult<serde_json::Value> {
        let path = format!("/inventory/{}", id);
        self.get(&self.build_path(&path)).await
    }

    /// 列出盘点任务（盘点任务即盘点单列表，对齐 /stock-takes）
    pub async fn list_stocktake_tasks(
        &self,
        page: i32,
        page_size: i32,
    ) -> ServiceClientResult<Vec<serde_json::Value>> {
        let path = format!("/stock-takes?page={}&page_size={}", page, page_size);
        self.get_items(&self.build_path(&path)).await
    }

    /// 创建盘点任务（对齐 WMS POST /stock-takes）
    pub async fn create_stock_take(
        &self,
        data: &serde_json::Value,
    ) -> ServiceClientResult<serde_json::Value> {
        self.post(&self.build_path("/stock-takes"), data).await
    }

    /// 创建盘点记录（对齐 WMS 实际路由 /stock-takes/{id}/items）
    pub async fn create_stocktake_record(
        &self,
        task_id: &str,
        data: &serde_json::Value,
    ) -> ServiceClientResult<serde_json::Value> {
        let path = format!("/stock-takes/{}/items", task_id);
        self.post(&self.build_path(&path), data).await
    }
}
