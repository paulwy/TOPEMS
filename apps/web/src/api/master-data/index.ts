/**
 * MDM · 主数据 API 统一出口（唯一目录：apps/web/src/api/master-data）
 *
 * 2026-11-30 归一：原 `api/master/`（MDM 治理 / 质量 / 血缘等 12 个文件）并入本目录，
 * `apiClient.masterData` 别名同步移除——客户端键统一为 `master-data`，
 * 前端统一用 `apiClient.masterData`（client.ts 的 getter，指向 services['master-data']）。
 */
import { aiGovernanceApi } from './aiGovernance';
import { commercialApi } from './commercial';
import { dataAssetCatalogApiV66 } from './dataAssetCatalogV66';
import { disasterRecoveryApi } from './disasterRecovery';
import { governanceApi } from './governance';
import { knowledgeGraphApi } from './knowledgeGraph';
import { lineageAnalyticsApi } from './lineageAnalytics';
import { masterDataSuppliersApi } from './suppliers';
import { masterDataSupplierCategoriesApi } from './supplierCategories';
import { qualityApi } from './quality';
import { schemaRegistryApi } from './schemaRegistry';
import { semanticSearchApi } from './semanticSearch';
import { versioningApi } from './versioning';

export { qualityApi } from './quality';
export { governanceApi } from './governance';
export { disasterRecoveryApi } from './disasterRecovery';
export { knowledgeGraphApi } from './knowledgeGraph';
export { semanticSearchApi } from './semanticSearch';
export { versioningApi } from './versioning';
export { dataAssetCatalogApiV66 } from './dataAssetCatalogV66';
export { schemaRegistryApi } from './schemaRegistry';
export { lineageAnalyticsApi } from './lineageAnalytics';
export { aiGovernanceApi } from './aiGovernance';
export { commercialApi } from './commercial';

export {
  masterDataSuppliersApi,
  type MasterDataSupplier,
  type MasterDataSupplierListParams,
  type MasterDataSupplierListResponse,
  type CreateMasterDataSupplierRequest,
  type UpdateMasterDataSupplierRequest,
} from './suppliers';

export {
  masterDataSupplierCategoriesApi,
  type MasterDataSupplierCategory,
} from './supplierCategories';

export const masterDataApi = {
  suppliers: masterDataSuppliersApi,
  supplierCategories: masterDataSupplierCategoriesApi,
  quality: qualityApi,
  governance: governanceApi,
  disasterRecovery: disasterRecoveryApi,
  knowledgeGraph: knowledgeGraphApi,
  semanticSearch: semanticSearchApi,
  versioning: versioningApi,
  dataAssetCatalogV66: dataAssetCatalogApiV66,
  schemaRegistry: schemaRegistryApi,
  lineageAnalytics: lineageAnalyticsApi,
  aiGovernance: aiGovernanceApi,
  commercial: commercialApi,
};

export default masterDataApi;
