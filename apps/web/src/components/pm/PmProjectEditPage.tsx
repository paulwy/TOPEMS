import React, { useCallback } from 'react';
import styles from './PmProjectEditPage.module.css';
import { useNavigate, useParams } from 'react-router-dom';
import { z } from 'zod';
import { FolderOpen, Calendar, DollarSign, Tag, FileText } from 'lucide-react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import FormPageTemplate from '@/components/templates/FormPageTemplate';
import type { FormSection } from '@/components/templates/FormPageTemplate';
import { PageContainer } from '@/components/common';
import { pmApi } from '@/api/pm';
import { useNotification } from '@/hooks/useNotification';
import { logger } from '@/utils/logger';
import { PM_PATHS } from '@/module-configs/pm/config';
import { QUERY_KEYS } from '@/lib/reactQuery';
import { toDateInputValue, toIsoDateTime } from '@/lib/formDate';
import i18n from '@/i18n';

const normalizeProjectType = (raw?: string | null): string => {
  const value = (raw || 'RESEARCH').trim().toUpperCase();
  if (value === 'R&D' || value === 'RD') return 'RESEARCH';
  return ['RESEARCH', 'PRODUCTION', 'CONSTRUCTION', 'DESIGN', 'SERVICE'].includes(value)
    ? value
    : 'RESEARCH';
};
const getProjectSchema = () =>
  z.object({
    name: z.string().trim().min(1, i18n.t('pm.pm_project_create_page.k0')),
    code: z.string().trim().min(1, i18n.t('pm.pm_project_create_page.k1')),
    project_type: z.enum(['RESEARCH', 'PRODUCTION', 'CONSTRUCTION', 'DESIGN', 'SERVICE']),
    description: z.string().optional(),
    budget: z
      .string()
      .refine((val) => !val || parseFloat(val) >= 0, i18n.t('pm.pm_project_create_page.k2')),
    leader: z.string().optional(),
    start_date: z.string().optional(),
    end_date: z.string().optional(),
    tags: z.string().optional(),
  });
type ProjectFormData = z.infer<ReturnType<typeof getProjectSchema>>;
const getProjectTypes = () => [
  {
    value: 'RESEARCH',
    label: i18n.t('pm.pm_project_create_page.k6'),
    description: i18n.t('pm.pm_project_create_page.k5'),
  },
  {
    value: 'PRODUCTION',
    label: i18n.t('pm.pm_project_create_page.k8'),
    description: i18n.t('pm.pm_project_create_page.k7'),
  },
  {
    value: 'CONSTRUCTION',
    label: i18n.t('pm.pm_project_create_page.k10'),
    description: i18n.t('pm.pm_project_create_page.k9'),
  },
  {
    value: 'DESIGN',
    label: i18n.t('pm.pm_project_create_page.k12'),
    description: i18n.t('pm.pm_project_create_page.k11'),
  },
  {
    value: 'SERVICE',
    label: i18n.t('pm.pm_project_create_page.k14'),
    description: i18n.t('pm.pm_project_create_page.k13'),
  },
];
const PmProjectEditPage: React.FC = () => {
  const navigate = useNavigate();
  const { id } = useParams<{ id: string }>();
  const { success, error } = useNotification();
  const queryClient = useQueryClient();

  const { data: detail, isLoading } = useQuery({
    queryKey: [QUERY_KEYS.PM.PROJECTS, id],
    queryFn: async () => {
      const res = await pmApi.projects.get(id as string);
      return res.data;
    },
    enabled: !!id,
  });

  const updateMutation = useMutation({
    mutationFn: async (data: ProjectFormData) => {
      return pmApi.projects.update(id as string, {
        name: data.name.trim(),
        code: data.code.trim(),
        project_type: data.project_type,
        description: data.description?.trim() || undefined,
        leader: data.leader?.trim() || undefined,
        start_date: toIsoDateTime(data.start_date),
        end_date: toIsoDateTime(data.end_date),
        budget: data.budget ? parseFloat(data.budget) : undefined,
        tags: data.tags?.trim() ? data.tags.split(',').map((t) => t.trim()) : undefined,
      });
    },
    onSuccess: (response) => {
      queryClient.invalidateQueries({
        queryKey: QUERY_KEYS.PM.PROJECTS,
        exact: false,
        refetchType: 'active',
      });
      if (response.code === 200) {
        success(i18n.t('pm.pm_project_create_page.k15'));
        navigate(`${PM_PATHS.projects}/${id}`);
      } else {
        error(response.message || i18n.t('pm.pm_project_create_page.k16'));
      }
    },
    onError: (err: unknown) => {
      logger.error('Failed to update project:', err);
      error(i18n.t('pm.pm_project_create_page.k17'));
    },
  });

  const handleSubmit = useCallback(
    (data: unknown) => {
      updateMutation.mutate(data as ProjectFormData);
    },
    [updateMutation]
  );
  const handleCancel = () => {
    navigate(`${PM_PATHS.projects}/${id}`);
  };
  const sections: FormSection[] = [
    {
      id: 'basic',
      title: i18n.t('pm.pm_project_create_page.k18'),
      description: i18n.t('pm.pm_project_create_page.k19'),
      icon: <FolderOpen className={styles.il1} />,
      collapsible: false,
      fields: [
        {
          name: 'name',
          label: i18n.t('pm.pm_project_create_page.k20'),
          type: 'text',
          required: true,
          placeholder: i18n.t('pm.pm_project_create_page.k21'),
        },
        {
          name: 'code',
          label: i18n.t('pm.pm_project_create_page.k22'),
          type: 'text',
          required: true,
          placeholder: i18n.t('pm.pm_project_create_page.k23'),
        },
        {
          name: 'project_type',
          label: i18n.t('pm.pm_project_create_page.k24'),
          type: 'select',
          required: true,
          options: getProjectTypes().map((type) => ({
            label: type.label,
            value: type.value,
          })),
          defaultValue: 'RESEARCH',
        },
      ],
    },
    {
      id: 'description',
      title: i18n.t('pm.pm_project_create_page.k25'),
      description: i18n.t('pm.pm_project_create_page.k26'),
      icon: <FileText className={styles.il2} />,
      collapsible: false,
      fields: [
        {
          name: 'description',
          label: i18n.t('pm.pm_project_create_page.k27'),
          type: 'textarea',
          rows: 3,
          placeholder: i18n.t('pages.pm_project_create_page.k0'),
        },
      ],
    },
    {
      id: 'budget',
      title: i18n.t('pm.pm_project_create_page.k28'),
      description: i18n.t('pm.pm_project_create_page.k29'),
      icon: <DollarSign className={styles.il3} />,
      collapsible: false,
      fields: [
        {
          name: 'budget',
          label: i18n.t('pm.pm_project_create_page.k30'),
          type: 'number',
          placeholder: i18n.t('pm.pm_project_create_page.k31'),
        },
        {
          name: 'leader',
          label: i18n.t('pm.pm_project_create_page.k32'),
          type: 'text',
          placeholder: i18n.t('pm.pm_project_create_page.k33'),
        },
      ],
    },
    {
      id: 'dates',
      title: i18n.t('pm.pm_project_create_page.k34'),
      description: i18n.t('pm.pm_project_create_page.k35'),
      icon: <Calendar className={styles.il4} />,
      collapsible: false,
      fields: [
        {
          name: 'start_date',
          label: i18n.t('pm.pm_project_create_page.k36'),
          type: 'date',
          placeholder: i18n.t('pm.pm_project_create_page.k37'),
        },
        {
          name: 'end_date',
          label: i18n.t('pm.pm_project_create_page.k38'),
          type: 'date',
          placeholder: i18n.t('pm.pm_project_create_page.k39'),
        },
      ],
    },
    {
      id: 'tags',
      title: i18n.t('pm.pm_project_create_page.k40'),
      description: i18n.t('pm.pm_project_create_page.k41'),
      icon: <Tag className={styles.il5} />,
      collapsible: false,
      fields: [
        {
          name: 'tags',
          label: i18n.t('pm.pm_project_create_page.k42'),
          type: 'text',
          placeholder: i18n.t('pm.pm_project_create_page.k43'),
        },
      ],
    },
  ];
  const defaultValues = detail
    ? {
        name: detail.name ?? '',
        code: detail.code ?? '',
        project_type: normalizeProjectType(detail.project_type),
        description: detail.description ?? '',
        budget: detail.budget != null ? String(detail.budget) : '',
        leader: detail.leader ?? '',
        start_date: toDateInputValue(detail.start_date),
        end_date: toDateInputValue(detail.end_date),
        tags: Array.isArray(detail.tags) ? detail.tags.join(',') : '',
      }
    : undefined;
  return (
    <PageContainer
      title={i18n.t('pm.pm_project_create_page.k44')}
      subtitle={i18n.t('pm.pm_project_create_page.k45')}
    >
      {isLoading || !detail ? (
        <FormPageTemplate
          title=''
          subtitle=''
          backHref={PM_PATHS.projects}
          breadcrumbs={[
            { label: i18n.t('pm.pm_project_create_page.k46'), href: '/dashboard' },
            { label: i18n.t('pm.pm_project_create_page.k47'), href: PM_PATHS.root },
            { label: i18n.t('pm.pm_project_create_page.k48'), href: PM_PATHS.projects },
            { label: i18n.t('pm.pm_project_create_page.k49') },
          ]}
          sections={sections}
          schema={getProjectSchema()}
          loading
          submitting={false}
          onSubmit={handleSubmit}
          onCancel={handleCancel}
          submitText={i18n.t('pm.pm_project_create_page.k50')}
          cancelText={i18n.t('pm.pm_project_create_page.k51')}
          columns={2}
          stickyFooter={false}
        />
      ) : (
        <FormPageTemplate
          title=''
          subtitle=''
          backHref={PM_PATHS.projects}
          breadcrumbs={[
            { label: i18n.t('pm.pm_project_create_page.k46'), href: '/dashboard' },
            { label: i18n.t('pm.pm_project_create_page.k47'), href: PM_PATHS.root },
            { label: i18n.t('pm.pm_project_create_page.k48'), href: PM_PATHS.projects },
            { label: i18n.t('pm.pm_project_create_page.k49') },
          ]}
          sections={sections}
          schema={getProjectSchema()}
          defaultValues={defaultValues}
          loading={isLoading}
          submitting={updateMutation.isPending}
          onSubmit={handleSubmit}
          onCancel={handleCancel}
          submitText={i18n.t('pm.pm_project_create_page.k50')}
          cancelText={i18n.t('pm.pm_project_create_page.k51')}
          columns={2}
          stickyFooter={true}
        />
      )}
    </PageContainer>
  );
};
export default PmProjectEditPage;
