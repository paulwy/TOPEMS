/**
 * AI · Copilot FAQ 管理页（/ai/copilot-faq）
 *
 * 后端 `/dsh/copilot/admin/faqs` 四条（列表 / 新建 / 更新 / 删除）此前前端零入口：
 * `api/ai/readOps2.ts` 只有一个 v74 占位 GET，没有任何页面调用，属于「字符串在、界面无」。
 *
 * 两处请求体整形：
 * - keywords 库侧 JSONB 数组，表单是逗号/顿号文本，提交前拆分；
 * - status 只有更新能改（新建后端写死 active），所以新建不提交 status。
 */
import React, { useMemo } from 'react';
import CrudPage from '@/components/templates/CrudPage';
import type { CrudApiAdapter } from '@/components/templates/CrudPage';
import { PageContainer } from '@/components/common';
import { adminFaqSchema } from '@/schemas/ai/adminFaq';
import adminFaqApi, {
  type AdminFaq,
  type CreateAdminFaqRequest,
  type UpdateAdminFaqRequest,
} from '@/api/ai/adminFaq';
import i18n from '@/i18n';

function toKeywords(value: unknown): string[] {
  if (Array.isArray(value)) return value.map((v) => String(v)).filter(Boolean);
  return String(value ?? '')
    .split(/[,，、]/)
    .map((s) => s.trim())
    .filter(Boolean);
}

function compact(obj: Record<string, unknown>): Record<string, unknown> {
  const out: Record<string, unknown> = {};
  Object.entries(obj).forEach(([k, v]) => {
    if (v === undefined || v === null || v === '') return;
    out[k] = v;
  });
  return out;
}

const CopilotFaqAdminPage: React.FC = () => {
  const apiAdapter = useMemo<CrudApiAdapter<AdminFaq>>(
    () => ({
      list: async (params) => {
        const res = await adminFaqApi.list({
          module: params?.module as string | undefined,
          q: params?.search as string | undefined,
        });
        const items = res.data ?? [];
        return { data: items, total: items.length };
      },
      create: async (data) => {
        const raw = data as unknown as Record<string, unknown>;
        const payload = {
          ...compact(raw),
          keywords: toKeywords(raw.keywords),
        } as unknown as CreateAdminFaqRequest;
        const res = await adminFaqApi.create(payload);
        return res.data as AdminFaq;
      },
      update: async (id, data) => {
        const raw = data as unknown as Record<string, unknown>;
        const payload = compact({
          ...raw,
          keywords: raw.keywords === undefined ? undefined : toKeywords(raw.keywords),
        }) as unknown as UpdateAdminFaqRequest;
        const res = await adminFaqApi.update(id, payload);
        return res.data as AdminFaq;
      },
      delete: async (id) => {
        await adminFaqApi.remove(id);
      },
    }),
    []
  );

  return (
    <PageContainer
      title={i18n.t('ai.copilot_faq_page.k12')}
      subtitle={i18n.t('ai.copilot_faq_page.k13')}
      maxWidth='xl'
    >
      <CrudPage
        schema={adminFaqSchema}
        apiAdapter={apiAdapter}
        breadcrumbs={[
          { label: i18n.t('ai.copilot_faq_page.k14'), href: '/dashboard' },
          { label: i18n.t('ai.copilot_faq_page.k15'), href: '/ai' },
          { label: i18n.t('ai.copilot_faq_page.k16') },
        ]}
      />
    </PageContainer>
  );
};

export default CopilotFaqAdminPage;
