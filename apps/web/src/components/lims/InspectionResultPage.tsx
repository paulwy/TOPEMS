import { useCallback, useEffect, useMemo, useState } from 'react';
import styles from './InspectionResultPage.module.css';
import { Typography } from '@mui/material';
import { Calendar, User, FileCheck, AlertCircle } from 'lucide-react';
import { ListPageTemplate } from '@/components/templates';
import type { ColumnDef } from '@/components/templates/list/types';
import { useTranslation } from 'react-i18next';
import { recordApi } from '@/api/lims';
import type { InspectionRecord, InspectionRecordListData } from '@/api/lims/types';
import { conclusionLabel } from '@/schemas/lims/conclusion';
import { formatDateTimeCell } from '@/schema-dsl/formatDate';

type InspectionResult = {
  id: string;
  recordNo: string;
  taskNo: string;
  itemName: string;
  result: string;
  conclusion: string;
  inspector: string;
  inspectionDate: string;
};

type ExtractedList = {
  rows: InspectionRecord[];
  total?: number;
};

function readTestDataString(testData: unknown, keys: string[]): string {
  if (!testData || typeof testData !== 'object') return '';

  const record = testData as Record<string, unknown>;
  for (const key of keys) {
    const value = record[key];
    if (typeof value === 'string' && value.trim()) return value;
    if (typeof value === 'number' && Number.isFinite(value)) return String(value);
  }
  return '';
}

function extractList(data: InspectionRecordListData | undefined): ExtractedList {
  if (Array.isArray(data)) {
    return { rows: data };
  }

  if (data && Array.isArray(data.items)) {
    const paginationTotal = (data as { pagination?: { total?: unknown } }).pagination?.total;
    const total =
      typeof data.total === 'number'
        ? data.total
        : typeof paginationTotal === 'number'
          ? paginationTotal
          : undefined;
    return { rows: data.items, total };
  }

  throw new Error('Invalid inspection record list payload');
}

function mapRecord(record: InspectionRecord, index: number): InspectionResult {
  const itemName =
    readTestDataString(record.test_data, ['step_name', 'item_name', 'name', 'test_item']) ||
    record.step_name ||
    '';
  const result =
    readTestDataString(record.test_data, ['result', 'value', 'conclusion']) || record.result || '';

  return {
    id: record.id || record.record_no || record.task_id || `inspection-record-${index}`,
    recordNo: record.record_no || '-',
    taskNo: record.task_no || record.task_id || '-',
    itemName: itemName || '-',
    result: result || '-',
    conclusion: conclusionLabel(record.conclusion),
    inspector: record.recorded_by || record.inspector || '-',
    inspectionDate: formatDateTimeCell(record.recorded_at) || '-',
  };
}

export default function InspectionResultPage() {
  const { t } = useTranslation();
  const [page, setPage] = useState(0);
  const [pageSize, setPageSize] = useState(10);
  const [data, setData] = useState<InspectionResult[]>([]);
  const [total, setTotal] = useState(0);
  const [isLoading, setIsLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    setIsLoading(true);
    setError(null);
    try {
      const response = await recordApi.list({
        page: page + 1,
        page_size: pageSize,
      });

      if (response.success === false) {
        throw new Error(response.message || 'Request failed');
      }

      const extracted = extractList(response.data);
      const rows = extracted.rows.map(mapRecord);
      setData(rows);

      if (typeof extracted.total === 'number') {
        setTotal(extracted.total);
      } else if (rows.length === pageSize) {
        // 当前后端直接返回数组且未提供 total；满页时仅用于启用下一页，
        // 最后一页会在拿到少于 pageSize 的数据后收敛。
        setTotal((page + 1) * pageSize);
      } else {
        setTotal(page * pageSize + rows.length);
      }
    } catch {
      setData([]);
      setTotal(0);
      setError(t('lims.inspection_result_page.load_failed'));
    } finally {
      setIsLoading(false);
    }
  }, [page, pageSize, t]);

  useEffect(() => {
    void load();
  }, [load]);

  const columns: ColumnDef<InspectionResult>[] = useMemo(
    () => [
      {
        id: 'recordNo',
        label: t('lims.inspection_result_page.col_record_no'),
        render: (row) => <Typography sx={{ fontWeight: 500 }}>{row.recordNo}</Typography>,
      },
      {
        id: 'taskNo',
        label: t('lims.inspection_result_page.col_task_no'),
        render: (row) => <span>{row.taskNo}</span>,
      },
      {
        id: 'itemName',
        label: t('lims.inspection_result_page.col_item_name'),
        render: (row) => <span>{row.itemName}</span>,
      },
      {
        id: 'result',
        label: t('lims.inspection_result_page.col_result'),
        render: (row) => (
          <span className={styles.il1}>
            <FileCheck size={14} />
            {row.result}
          </span>
        ),
      },
      {
        id: 'conclusion',
        label: t('lims.inspection_result_page.col_status'),
        render: (row) => (
          <span className={styles.il2}>
            <AlertCircle size={14} />
            {row.conclusion}
          </span>
        ),
      },
      {
        id: 'inspector',
        label: t('lims.inspection_result_page.col_inspector'),
        render: (row) => (
          <span className={styles.il3}>
            <User size={14} />
            {row.inspector}
          </span>
        ),
      },
      {
        id: 'inspectionDate',
        label: t('lims.inspection_result_page.col_inspection_date'),
        render: (row) => (
          <span className={styles.il4}>
            <Calendar size={14} />
            {row.inspectionDate}
          </span>
        ),
      },
    ],
    [t]
  );

  return (
    <ListPageTemplate<InspectionResult>
      title={t('lims.inspection_result_page.k0')}
      columns={columns}
      data={data}
      loading={isLoading}
      error={error ?? undefined}
      onRefresh={load}
      pagination={{
        page,
        pageSize,
        total,
        pageBase: 0,
        onPageChange: setPage,
        onPageSizeChange: (size) => {
          setPageSize(size);
          setPage(0);
        },
      }}
      emptyMessage={t('lims.inspection_result_page.empty')}
    />
  );
}
