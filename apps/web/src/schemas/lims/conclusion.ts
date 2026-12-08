/**
 * LIMS 检验结论（记录/任务上的 conclusion 列）的展示与选项。
 *
 * 数据层只存 qualified / unqualified / pending 三个码值（空串代表未出结论），
 * 中文与英文都由 i18n 提供，不再把「合格」这类词当值。
 */
import {
  LIMS_CONCLUSION_CODES,
  LIMS_CONCLUSION_LABEL_KEY,
  type LimsConclusionCode,
} from '@topems/shared-types';

import i18n from '@/i18n';

export interface ConclusionOption {
  value: LimsConclusionCode | '';
  label: string;
}

/** 下拉选项：含「未出结论」空值项，放在最前。 */
export function buildConclusionOptions(emptyLabel: string): ConclusionOption[] {
  return [
    { value: '', label: emptyLabel },
    ...LIMS_CONCLUSION_CODES.map((code) => ({
      value: code,
      label: i18n.t(LIMS_CONCLUSION_LABEL_KEY[code]),
    })),
  ];
}

/** 把库里的码值转成展示文案；空值/未知值原样回显，避免把脏数据藏起来。 */
export function conclusionLabel(value?: string | null): string {
  if (!value) return '-';
  const code = LIMS_CONCLUSION_CODES.find((c) => c === value);
  return code ? i18n.t(LIMS_CONCLUSION_LABEL_KEY[code]) : value;
}
