import React, { useState, useEffect, useMemo } from 'react';
import { useNavigate, useParams } from 'react-router-dom';
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query';
import { z } from 'zod';
import { FormPageTemplate, type FormSection } from '@/components/templates/FormPageTemplate';
import { PageContainer } from '@/components/common';
import { rdApi } from '@/api/rd';
import { useNotificationStore } from '@/store';
import type { TeamMember, CreateProjectRequest, UpdateProjectRequest } from '@/api/rd';
import { RD_PATHS } from '@/module-configs/rd/config';
import { QUERY_KEYS, CACHE_DURATIONS } from '@/lib/reactQuery';
import { toDateInputValue, toIsoDateTime } from '@/lib/formDate';
import { logger } from '@/utils/logger';
import i18n from '@/i18n';

const toApiProjectType = (raw?: string): string => {
  const value = (raw || '').trim().toUpperCase();
  if (value === 'R&D' || value === 'RD' || value === 'RESEARCH') return 'RD';
  if (['PRODUCTION', 'DESIGN', 'CONSTRUCTION', 'SERVICE'].includes(value)) return value;
  return 'RD';
};
const toApiRiskLevel = (raw?: string): string => {
  const value = (raw || '').trim().toUpperCase();
  if (['LOW', 'MEDIUM', 'HIGH', 'CRITICAL'].includes(value)) return value;
  return 'MEDIUM';
};
const requiredMsg = (field: string) => i18n.t('rd.form_validation.required', { field });
const projectSchema = z.object({
  name: z
    .string()
    .trim()
    .min(1, requiredMsg(i18n.t('rd.project_create_page.field.name'))),
  code: z
    .string()
    .trim()
    .min(1, requiredMsg(i18n.t('rd.project_create_page.field.code'))),
  project_type: z.enum(['RD', 'PRODUCTION', 'DESIGN', 'CONSTRUCTION', 'SERVICE']),
  description: z.string().optional(),
  leader: z
    .string()
    .trim()
    .min(1, requiredMsg(i18n.t('rd.project_create_page.field.leader'))),
  start_date: z.string().min(1, requiredMsg(i18n.t('rd.project_create_page.field.start_date'))),
  end_date: z.string().optional(),
  budget: z.string().refine(
    (val) => !val || parseFloat(val) >= 0,
    i18n.t('rd.form_validation.non_negative', {
      field: i18n.t('rd.project_create_page.field.budget'),
    })
  ),
  risklevel: z.string().optional(),
  priority: z.union([z.string(), z.number()]).optional(),
});
const RsProjectCreatePage: React.FC = () => {
  const navigate = useNavigate();
  const { id } = useParams<{ id: string }>();
  const isEdit = Boolean(id);
  const queryClient = useQueryClient();
  const { addNotification } = useNotificationStore();
  const [teamMembers, setTeamMembers] = useState<TeamMember[]>([]);
  const [tags, setTags] = useState<string[]>([]);
  const projectTypes = useMemo(
    () => [
      { value: 'RD', label: i18n.t('rd.project_type.backend_rd') },
      { value: 'PRODUCTION', label: i18n.t('rd.project_type.backend_production') },
      { value: 'DESIGN', label: i18n.t('rd.project_type.backend_design') },
      { value: 'CONSTRUCTION', label: i18n.t('rd.project_type.backend_construction') },
      { value: 'SERVICE', label: i18n.t('rd.project_type.backend_service') },
    ],
    []
  );
  const riskLevels = useMemo(
    () => [
      { value: 'LOW', label: i18n.t('rd.risk_level.low') },
      { value: 'MEDIUM', label: i18n.t('rd.risk_level.medium') },
      { value: 'HIGH', label: i18n.t('rd.risk_level.high') },
      { value: 'CRITICAL', label: i18n.t('rd.risk_level.extreme') },
    ],
    []
  );
  const priorities = [
    { label: i18n.t('rd.priority.normal'), value: 2 },
    { label: i18n.t('rd.priority.important'), value: 3 },
    { label: i18n.t('rd.priority.urgent'), value: 4 },
    { label: i18n.t('rd.priority.strategic'), value: 5 },
  ];
  const projectQuery = useQuery({
    queryKey: QUERY_KEYS.RD.PROJECT(id || ''),
    queryFn: async () => {
      const response = await rdApi.getProject(id || '');
      if (!response.success || !response.data) {
        throw new Error(
          response.message || i18n.t('rd.project_create_page.error.load_project_failed')
        );
      }
      return response.data;
    },
    enabled: isEdit && !!id,

    staleTime: CACHE_DURATIONS.MEDIUM,
  });
  useEffect(() => {
    if (projectQuery.data) {
      setTeamMembers(projectQuery.data.team_members || []);
      setTags(projectQuery.data.tags || []);
    }
  }, [projectQuery.data]);
  const submitMutation = useMutation({
    mutationFn: async (params: {
      isEdit: boolean;
      id?: string;
      requestData: Record<string, unknown>;
    }) => {
      if (params.isEdit && params.id) {
        const response = await rdApi.updateProject(
          params.id,
          params.requestData as unknown as UpdateProjectRequest
        );
        if (!response.success) {
          throw new Error(response.message || i18n.t('rd.project_create_page.error.update_failed'));
        }
        return response;
      } else {
        const response = await rdApi.createProject(
          params.requestData as unknown as CreateProjectRequest
        );
        if (!response.success) {
          throw new Error(response.message || i18n.t('rd.project_create_page.error.create_failed'));
        }
        return response;
      }
    },
    onSuccess: () => {
      queryClient.invalidateQueries({
        queryKey: QUERY_KEYS.RD.PROJECTS,
        exact: false,
        refetchType: 'active',
      });
      addNotification({
        type: 'success',
        title: isEdit
          ? i18n.t('rd.project_create_page.notification.update_success_title')
          : i18n.t('rd.project_create_page.notification.create_success_title'),
        message: isEdit
          ? i18n.t('rd.project_create_page.notification.update_success_message')
          : i18n.t('rd.project_create_page.notification.create_success_message'),
      });
      navigate(RD_PATHS.project);
    },
    onError: (error: unknown) => {
      logger.error(i18n.t('pages.rs_project_create_page.k0'), error);
      addNotification({
        type: 'error',
        title: i18n.t('rd.project_create_page.notification.submit_failed_title'),
        message:
          error instanceof Error
            ? error.message
            : i18n.t('rd.project_create_page.notification.submit_failed_message'),
      });
    },
  });
  const loading = projectQuery.isLoading;
  const submitting = submitMutation.isPending;
  const error = projectQuery.error
    ? i18n.t('rd.project_create_page.error.load_project_failed')
    : undefined;
  const defaultValues = useMemo(() => {
    if (!isEdit || !projectQuery.data) {
      return {
        name: '',
        code: '',
        description: '',
        project_type: 'RD',
        leader: '',
        start_date: '',
        end_date: '',
        budget: '',
        risklevel: 'MEDIUM',
        priority: 2,
      };
    }
    const project = projectQuery.data;
    return {
      name: project.name || project.project_name || '',
      code: project.code || '',
      description: project.description || '',
      project_type: toApiProjectType(project.project_type),
      leader: project.leader || '',
      start_date: toDateInputValue(project.start_date),
      end_date: toDateInputValue(project.end_date),
      budget: project.budget != null ? String(project.budget) : '',
      risklevel: toApiRiskLevel(project.risk_level ?? project.risklevel),
      priority: project.priority ?? 2,
    };
  }, [isEdit, projectQuery.data]);
  const sections: FormSection[] = [
    {
      id: 'basic',
      title: i18n.t('rd.project_create_page.section.basic_title'),
      description: i18n.t('rd.project_create_page.section.basic_description'),
      collapsible: true,
      defaultExpanded: true,
      fields: [
        {
          name: 'name',
          label: i18n.t('rd.project_create_page.field.name'),
          type: 'text',
          required: true,
          placeholder: i18n.t('rd.project_create_page.field.name_placeholder'),
        },
        {
          name: 'code',
          label: i18n.t('rd.project_create_page.field.code'),
          type: 'text',
          required: true,
          disabled: isEdit,
          placeholder: i18n.t('rd.project_create_page.field.code_placeholder'),
          helperText: i18n.t('rd.project_create_page.field.code_helper'),
        },
        {
          name: 'project_type',
          label: i18n.t('rd.project_create_page.field.project_type'),
          type: 'select',
          required: true,
          options: projectTypes,
        },
        {
          name: 'leader',
          label: i18n.t('rd.project_create_page.field.leader'),
          type: 'text',
          required: true,
          placeholder: i18n.t('rd.project_create_page.field.leader_placeholder'),
        },
        {
          name: 'description',
          label: i18n.t('rd.project_create_page.field.description'),
          type: 'textarea',
          rows: 4,
          placeholder: i18n.t('rd.project_create_page.field.description_placeholder'),
        },
      ],
    },
    {
      id: 'timing',
      title: i18n.t('rd.project_create_page.section.timing_title'),
      description: i18n.t('rd.project_create_page.section.timing_description'),
      collapsible: true,
      defaultExpanded: true,
      fields: [
        {
          name: 'start_date',
          label: i18n.t('rd.project_create_page.field.start_date'),
          type: 'date',
          required: true,
        },
        {
          name: 'end_date',
          label: i18n.t('rd.project_create_page.field.end_date'),
          type: 'date',
        },
        {
          name: 'budget',
          label: i18n.t('rd.project_create_page.field.budget'),
          type: 'number',
          placeholder: i18n.t('rd.project_create_page.field.budget_placeholder'),
          helperText: i18n.t('rd.project_create_page.field.budget_helper'),
        },
      ],
    },
    {
      id: 'risk',
      title: i18n.t('rd.project_create_page.section.risk_title'),
      description: i18n.t('rd.project_create_page.section.risk_description'),
      collapsible: true,
      defaultExpanded: true,
      fields: [
        {
          name: 'risklevel',
          label: i18n.t('rd.project_create_page.field.risklevel'),
          type: 'select',
          options: riskLevels,
        },
        {
          name: 'priority',
          label: i18n.t('rd.project_create_page.field.priority'),
          type: 'select',
          options: priorities.map((p) => ({ label: p.label, value: p.value })),
        },
      ],
    },
  ];
  const handleSubmit = async (data: unknown) => {
    const formData = data as unknown as Record<string, unknown>;
    const requestData = {
      name: formData.name as string,
      code: formData.code as string,
      description: (formData.description as string) || undefined,
      project_type: toApiProjectType(formData.project_type as string),
      leader: formData.leader as string,
      team_members: teamMembers.length > 0 ? teamMembers : undefined,
      start_date: toIsoDateTime(formData.start_date as string) ?? '',
      end_date: toIsoDateTime((formData.end_date as string) || undefined),
      // 金额按契约以字符串提交，避免 number 中转丢精度（后端 number/字符串双收）
      budget: formData.budget ? String(formData.budget).trim() : undefined,
      risk_level: formData.risklevel as string,
      priority: formData.priority ? Number(formData.priority) : undefined,
      tags: tags.length > 0 ? tags : undefined,
    };
    await submitMutation.mutateAsync({ isEdit, id, requestData });
  };
  const handleCancel = () => {
    navigate(RD_PATHS.project);
  };
  return (
    <PageContainer
      title={
        isEdit
          ? i18n.t('rd.project_create_page.title_edit')
          : i18n.t('rd.project_create_page.title_create')
      }
      subtitle={
        isEdit
          ? i18n.t('rd.project_create_page.subtitle_edit')
          : i18n.t('rd.project_create_page.subtitle_create')
      }
    >
      <FormPageTemplate
        title=''
        subtitle=''
        backHref={RD_PATHS.project}
        sections={sections}
        schema={projectSchema}
        defaultValues={defaultValues}
        loading={loading}
        submitting={submitting}
        error={error}
        onSubmit={handleSubmit}
        onCancel={handleCancel}
        submitText={
          isEdit
            ? i18n.t('rd.project_create_page.submit_text_edit')
            : i18n.t('rd.project_create_page.submit_text_create')
        }
        columns={2}
        showValidationHints
        validationToasts={[
          { message: i18n.t('rd.project_create_page.validation.submit_success'), type: 'success' },
          { message: i18n.t('rd.project_create_page.validation.submit_failed'), type: 'error' },
        ]}
      />
    </PageContainer>
  );
};
export default RsProjectCreatePage;
