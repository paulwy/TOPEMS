import React, { useMemo } from 'react';
import styles from './HrmEmployeeEditPage.module.css';
import { useParams, useNavigate } from 'react-router-dom';
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query';
import { QUERY_KEYS, CACHE_DURATIONS } from '@/lib/reactQuery';
import { z } from 'zod';
import { User, Mail, MapPin, Briefcase } from 'lucide-react';
import FormPageTemplate from '@/components/templates/FormPageTemplate';
import type { FormSection } from '@/components/templates/FormPageTemplate';
import { PageContainer } from '@/components/common';
import {
  employeeApi,
  departmentApi,
  positionApi,
  type Employee,
  type Department,
  type Position,
} from '@/api/hrm';
import { useNotification } from '@/hooks/useNotification';
import { useDictionary } from '@/hooks/useDictionary';
import { HRM_PATHS } from '@/module-configs/hrm/config';
import { logger } from '@/utils/logger';

import { useTranslation } from 'react-i18next';
import i18n from '@/i18n';

const employeeSchema = z.object({
  name: z.string().trim().min(1, i18n.t('hrm.hrm_employee_edit_page.k0')),
  employee_no: z.string().trim().min(1, i18n.t('hrm.hrm_employee_edit_page.k1')),
  email: z
    .string()
    .trim()
    .email(i18n.t('hrm.hrm_employee_edit_page.k2'))
    .or(z.literal(''))
    .optional(),
  phone: z.string().optional(),
  gender: z.enum(['male', 'female']).or(z.literal('')).default('male'),
  birth_date: z.string().optional(),
  department_id: z.string().optional(),
  position_id: z.string().optional(),
  hire_date: z.string().optional(),
  status: z.enum(['active', 'probation', 'resigned']).or(z.literal('')).default('active'),
  address: z.string().optional(),
  joblevel: z.string().optional(),
  employee_type: z.string().optional(),
  education: z.string().optional(),
  work_location: z.string().optional(),
  emergency_contact: z.string().optional(),
  emergency_phone: z.string().optional(),
  emergency_relation: z.string().optional(),
});

// 档位码内置兜底（字典 employee_grade 未播种/加载失败时使用，与后端 shared/grade.rs GRADES 对齐）
const GRADE_OPTIONS = ['P5', 'P6', 'P7', 'P8', 'M1', 'M2'].map((v) => ({ label: v, value: v }));

// 用工类型标准集（kebab-case，与后端 shared/enums.rs EMPLOYMENT_TYPES 对齐）
const EMPLOYMENT_TYPE_OPTIONS = [
  { value: 'full-time', label: i18n.t('hrm.employee.employment_fulltime', '全职') },
  { value: 'part-time', label: i18n.t('hrm.employee.employment_parttime', '兼职') },
  { value: 'contractor', label: i18n.t('hrm.employee.employment_contractor', '外包') },
  { value: 'intern', label: i18n.t('hrm.employee.employment_intern', '实习') },
];

const EDUCATION_OPTIONS = ['中专', '大专', '本科', '硕士', '博士'].map((v) => ({
  label: v,
  value: v,
}));

type EmployeeFormData = z.infer<typeof employeeSchema>;

const HrmEmployeeEditPage: React.FC = () => {
  const { t } = useTranslation();
  const { id } = useParams<{ id: string }>();
  const navigate = useNavigate();
  const { success, error } = useNotification();
  const queryClient = useQueryClient();

  const employeeQuery = useQuery<Employee | null>({
    queryKey: QUERY_KEYS.HRM.EMPLOYEE(id || ''),
    enabled: !!id,
    queryFn: async () => {
      if (!id) {
        throw new Error(t('hrm.hrm_employee_edit_page.employee_id_invalid'));
      }
      const res = await employeeApi.get(id);
      if (res.code !== 200 || !res.data) {
        throw new Error(t('hrm.hrm_employee_edit_page.fail'));
      }
      return res.data;
    },

    staleTime: CACHE_DURATIONS.MEDIUM,
  });

  const departmentsQuery = useQuery<Department[]>({
    queryKey: QUERY_KEYS.HRM.DEPARTMENTS,
    queryFn: async () => {
      const res = await departmentApi.list({ page_size: 100 });
      if (res.code === 200 && res.data) {
        return res.data.items || [];
      }
      return [];
    },

    staleTime: CACHE_DURATIONS.MEDIUM,
  });

  const positionsQuery = useQuery<Position[]>({
    queryKey: QUERY_KEYS.HRM.POSITION,
    queryFn: async () => {
      const res = await positionApi.list({ page_size: 100 });
      if (res.code === 200 && res.data) {
        return res.data.items || [];
      }
      return [];
    },

    staleTime: CACHE_DURATIONS.MEDIUM,
  });

  const employee = employeeQuery.data ?? null;
  const departments = departmentsQuery.data || [];
  const positions = positionsQuery.data || [];
  const loading = employeeQuery.isLoading || departmentsQuery.isLoading || positionsQuery.isLoading;

  // 职级档位由字典 employee_grade 驱动（后端平台预置 ∪ 本租户覆盖）；
  // 字典未播种或加载失败时回退内置码表。
  const { items: gradeDictItems } = useDictionary('employeeGrade');
  const gradeOptions =
    gradeDictItems.length > 0
      ? gradeDictItems.map((it) => ({ label: it.name_zh || it.code, value: it.code }))
      : GRADE_OPTIONS;

  const updateMutation = useMutation({
    mutationFn: async (args: { id: string; data: EmployeeFormData }) => {
      if (!args.data.name || !args.data.employee_no) {
        throw new Error(t('hrm.hrm_employee_edit_page.please_fill'));
      }
      const res = await employeeApi.update(args.id, {
        ...args.data,
        birth_date: args.data.birth_date || undefined,
        hire_date: args.data.hire_date || undefined,
        department_id: args.data.department_id || undefined,
        position_id: args.data.position_id || undefined,
        joblevel: args.data.joblevel || undefined,
        employee_type: args.data.employee_type || undefined,
        education: args.data.education || undefined,
        work_location: args.data.work_location || undefined,
        emergency_contact: args.data.emergency_contact || undefined,
        emergency_phone: args.data.emergency_phone || undefined,
        emergency_relation: args.data.emergency_relation || undefined,
      });
      if (res.code !== 200) {
        throw new Error(res.message || t('hrm.hrm_employee_edit_page.update'));
      }
      return res;
    },
    onSuccess: () => {
      success(t('hrm.hrm_employee_edit_page.update_1'));
      queryClient.invalidateQueries({
        queryKey: QUERY_KEYS.HRM.EMPLOYEES,
        exact: false,
        refetchType: 'active',
      });
      if (id) {
        queryClient.invalidateQueries({
          queryKey: QUERY_KEYS.HRM.EMPLOYEE(id),
          exact: false,
          refetchType: 'active',
        });
        navigate(HRM_PATHS.employeeDetail.replace(':id', id));
      }
    },
    onError: (err: Error) => {
      logger.error('Failed to update employee:', err);
      error(err.message || t('hrm.hrm_employee_edit_page.update_2'));
    },
  });

  const handleSubmit = (data: unknown) => {
    if (!id) {
      error(t('hrm.hrm_employee_edit_page.employee_id_invalid'));
      return;
    }
    const formData = data as EmployeeFormData;
    if (!formData.name || !formData.employee_no) {
      error(t('hrm.hrm_employee_edit_page.please_fill'));
      return;
    }
    updateMutation.mutate({ id, data: formData });
  };

  const submitting = updateMutation.isPending;

  const defaultValues = useMemo(() => {
    if (!employee) return {};
    return {
      name: employee.name || '',
      employee_no: employee.employee_no || '',
      email: employee.email || '',
      phone: employee.phone || '',
      gender: employee.gender || 'male',
      birth_date: employee.birth_date || '',
      department_id: employee.department_id || '',
      position_id: employee.position_id || '',
      hire_date: employee.hire_date || '',
      status: employee.status || 'active',
      address: employee.address || '',
      joblevel: employee.joblevel || '',
      employee_type: employee.employee_type || '',
      education: employee.education || '',
      work_location: employee.work_location || '',
      emergency_contact: employee.emergency_contact || '',
      emergency_phone: employee.emergency_phone || '',
      emergency_relation: employee.emergency_relation || '',
    };
  }, [employee]);

  const handleCancel = () => {
    if (id) {
      navigate(HRM_PATHS.employeeDetail.replace(':id', id));
    } else {
      navigate(HRM_PATHS.employees);
    }
  };

  const sections: FormSection[] = [
    {
      id: 'basic',
      title: t('hrm.hrm_employee_edit_page.info'),
      description: t('hrm.hrm_employee_edit_page.info_1'),
      icon: <User className={styles.il1} />,
      collapsible: false,
      fields: [
        {
          name: 'name',
          label: t('hrm.hrm_employee_edit_page.name_label'),
          type: 'text',
          required: true,
          placeholder: t('hrm.hrm_employee_edit_page.please_input_1'),
        },
        {
          name: 'employee_no',
          label: t('hrm.hrm_employee_edit_page.employee_no_short'),
          type: 'text',
          required: true,
          placeholder: t('hrm.hrm_employee_edit_page.please_input_2'),
        },
        {
          name: 'gender',
          label: t('hrm.hrm_employee_edit_page.gender'),
          type: 'select',
          options: [
            { label: t('hrm.hrm_employee_edit_page.male'), value: 'male' },
            { label: t('hrm.hrm_employee_edit_page.female'), value: 'female' },
          ],
        },
        {
          name: 'birth_date',
          label: t('hrm.hrm_employee_edit_page.date'),
          type: 'date',
          placeholder: t('hrm.hrm_employee_edit_page.please_select'),
        },
      ],
    },
    {
      id: 'contact',
      title: t('hrm.hrm_employee_edit_page.contact_info'),
      description: t('hrm.hrm_employee_edit_page.info_2'),
      icon: <Mail className={styles.il2} />,
      collapsible: false,
      fields: [
        {
          name: 'email',
          label: t('hrm.hrm_employee_edit_page.email'),
          type: 'email',
          placeholder: t('hrm.hrm_employee_edit_page.please_input_3'),
        },
        {
          name: 'phone',
          label: t('hrm.hrm_employee_edit_page.mobile_no'),
          type: 'text',
          placeholder: t('hrm.hrm_employee_edit_page.please_input_4'),
        },
        {
          name: 'address',
          label: t('hrm.hrm_employee_edit_page.address'),
          type: 'text',
          placeholder: t('hrm.hrm_employee_edit_page.please_input_5'),
          span: 2,
        },
      ],
    },
    {
      id: 'work',
      title: t('hrm.hrm_employee_edit_page.info_3'),
      description: t('hrm.hrm_employee_edit_page.info_4'),
      icon: <Briefcase className={styles.il3} />,
      collapsible: false,
      fields: [
        {
          name: 'department_id',
          label: t('hrm.hrm_employee_edit_page.department'),
          type: 'select',
          options: departments.map((dept) => ({
            label: dept.name,
            value: dept.id,
          })),
          placeholder: t('hrm.hrm_employee_edit_page.please_select_1'),
        },
        {
          name: 'position_id',
          label: t('hrm.hrm_employee_edit_page.position'),
          type: 'select',
          options: positions.map((pos) => ({
            label: pos.name,
            value: pos.id,
          })),
          placeholder: t('hrm.hrm_employee_edit_page.please_select_2'),
        },
        {
          name: 'hire_date',
          label: t('hrm.hrm_employee_edit_page.date_1'),
          type: 'date',
          placeholder: t('hrm.hrm_employee_edit_page.please_select_3'),
        },
        {
          name: 'status',
          label: t('hrm.hrm_employee_edit_page.status'),
          type: 'select',
          options: [
            { label: t('hrm.hrm_employee_edit_page.employed'), value: 'active' },
            { label: t('hrm.hrm_employee_edit_page.probation_period'), value: 'probation' },
            { label: t('hrm.hrm_employee_edit_page.resigned'), value: 'resigned' },
          ],
        },
        {
          name: 'joblevel',
          label: t('hrm.employee.k24'),
          type: 'select',
          options: [{ label: '-', value: '' }, ...gradeOptions],
          placeholder: t('hrm.hrm_employee_edit_page.please_select_2'),
        },
        {
          name: 'employee_type',
          label: t('hrm.employee.k28'),
          type: 'select',
          options: [{ label: '-', value: '' }, ...EMPLOYMENT_TYPE_OPTIONS],
        },
        {
          name: 'education',
          label: t('hrm.employee.k29'),
          type: 'select',
          options: [{ label: '-', value: '' }, ...EDUCATION_OPTIONS],
        },
        {
          name: 'work_location',
          label: t('hrm.employee.work_location', '工作地点'),
          type: 'text',
          placeholder: t('hrm.hrm_employee_edit_page.please_input_5'),
        },
      ],
    },
    {
      id: 'emergency',
      title: t('hrm.hrm_employee_edit_page.contact'),
      description: t('hrm.hrm_employee_edit_page.contact_1'),
      icon: <MapPin className={styles.il4} />,
      collapsible: false,
      fields: [
        {
          name: 'emergency_contact',
          label: t('hrm.hrm_employee_edit_page.contact'),
          type: 'text',
          placeholder: t('hrm.hrm_employee_edit_page.contact_2'),
        },
        {
          name: 'emergency_phone',
          label: t('hrm.hrm_employee_edit_page.phone'),
          type: 'text',
          placeholder: t('hrm.hrm_employee_edit_page.please_input_6'),
        },
        {
          name: 'emergency_relation',
          label: t('hrm.hrm_employee_edit_page.relation', '与本人关系'),
          type: 'text',
          placeholder: t('hrm.hrm_employee_edit_page.relation_ph', '如：父亲 / 配偶'),
        },
      ],
    },
  ];

  return (
    <PageContainer
      title={t('hrm.hrm_employee_edit_page.edit')}
      subtitle={t('hrm.hrm_employee_edit_page.info_5')}
    >
      <FormPageTemplate
        title=''
        subtitle=''
        backHref={HRM_PATHS.employees}
        breadcrumbs={[
          { label: t('hrm.hrm_employee_edit_page.home'), href: '/dashboard' },
          { label: t('hrm.hrm_employee_edit_page.human_resources'), href: '/hrm' },
          { label: t('hrm.hrm_employee_edit_page.employee_management'), href: '/hrm/employees' },
          { label: t('hrm.hrm_employee_edit_page.edit') },
        ]}
        sections={sections}
        schema={employeeSchema}
        defaultValues={defaultValues}
        loading={loading}
        submitting={submitting}
        onSubmit={handleSubmit}
        onCancel={handleCancel}
        submitText={t('hrm.hrm_employee_edit_page.save')}
        cancelText={t('hrm.hrm_employee_edit_page.cancel')}
        columns={3}
        stickyFooter={true}
      />
    </PageContainer>
  );
};

export default HrmEmployeeEditPage;
