import type { EntitySchema } from '@/schema-dsl';
import i18n from '@/i18n';
import { loadEhsHazardousMaterialOptions } from '@/schemas/dynamicLoaders';

/**
 * 危险品 MSDS 安全技术说明书（ehs.qa_ehs_msds）
 *
 * 一棵危险品一份 MSDS：material_name 由服务端按 material_id 回填，
 * 创建走 POST /hazardous-materials/{material_id}/msds。
 */
export const materialMsdsSchema: EntitySchema = {
  entity: 'ehsMaterialMsds',
  title: i18n.t('ehs.material_msds.k0'),
  description: i18n.t('ehs.material_msds.k1'),

  api: {
    module: 'ehs',
    resource: 'msds',
  },

  permissionResource: 'ehs:hazardous_material',

  dynamicOptions: [
    {
      field: 'material_id',
      queryKey: ['ehs', 'hazardousMaterials', 'forMsds'],
      loader: loadEhsHazardousMaterialOptions,
    },
  ],

  fields: [
    {
      name: 'material_id',
      label: i18n.t('ehs.material_msds.k2'),
      type: 'select',
      required: true,
      readonlyOnEdit: true,
    },
    {
      name: 'material_name',
      label: i18n.t('ehs.material_msds.k3'),
      type: 'text',
      showInForm: false,
      readonlyOnEdit: true,
      listWidth: 160,
      validation: [{ type: 'maxLength', value: 256 }],
    },
    {
      name: 'product_name',
      label: i18n.t('ehs.material_msds.k4'),
      type: 'text',
      listWidth: 160,
      validation: [{ type: 'maxLength', value: 256 }],
    },
    {
      name: 'version',
      label: i18n.t('ehs.material_msds.k5'),
      type: 'text',
      listWidth: 90,
      validation: [{ type: 'maxLength', value: 32 }],
    },
    {
      name: 'manufacturer',
      label: i18n.t('ehs.material_msds.k6'),
      type: 'text',
      showInList: false,
      validation: [{ type: 'maxLength', value: 256 }],
    },
    {
      name: 'emergency_phone',
      label: i18n.t('ehs.material_msds.k7'),
      type: 'text',
      showInList: false,
      validation: [{ type: 'maxLength', value: 64 }],
    },
    {
      name: 'hazard_no',
      label: i18n.t('ehs.material_msds.k8'),
      type: 'text',
      showInList: false,
      validation: [{ type: 'maxLength', value: 32 }],
    },
    {
      name: 'hazard_identification',
      label: i18n.t('ehs.material_msds.k9'),
      type: 'textarea',
      showInList: false,
    },
    {
      name: 'composition_info',
      label: i18n.t('ehs.material_msds.k10'),
      type: 'textarea',
      showInList: false,
    },
    {
      name: 'first_aid_measures',
      label: i18n.t('ehs.material_msds.k11'),
      type: 'textarea',
      showInList: false,
    },
    {
      name: 'fire_fighting_measures',
      label: i18n.t('ehs.material_msds.k12'),
      type: 'textarea',
      showInList: false,
    },
    {
      name: 'accidental_release_measures',
      label: i18n.t('ehs.material_msds.k13'),
      type: 'textarea',
      showInList: false,
    },
    {
      name: 'handling_and_storage',
      label: i18n.t('ehs.material_msds.k14'),
      type: 'textarea',
      showInList: false,
    },
    {
      name: 'exposure_controls',
      label: i18n.t('ehs.material_msds.k15'),
      type: 'textarea',
      showInList: false,
    },
    {
      name: 'physical_chemical_properties',
      label: i18n.t('ehs.material_msds.k16'),
      type: 'textarea',
      showInList: false,
    },
    {
      name: 'reactivity_info',
      label: i18n.t('ehs.material_msds.k17'),
      type: 'textarea',
      showInList: false,
    },
    {
      name: 'toxicological_info',
      label: i18n.t('ehs.material_msds.k18'),
      type: 'textarea',
      showInList: false,
    },
    {
      name: 'ecological_info',
      label: i18n.t('ehs.material_msds.k19'),
      type: 'textarea',
      showInList: false,
    },
    {
      name: 'disposal_considerations',
      label: i18n.t('ehs.material_msds.k20'),
      type: 'textarea',
      showInList: false,
    },
    {
      name: 'transport_info',
      label: i18n.t('ehs.material_msds.k21'),
      type: 'textarea',
      showInList: false,
    },
    {
      name: 'regulatory_info',
      label: i18n.t('ehs.material_msds.k22'),
      type: 'textarea',
      showInList: false,
    },
    {
      name: 'other_info',
      label: i18n.t('ehs.material_msds.k23'),
      type: 'textarea',
      showInList: false,
    },
  ],

  list: {
    searchFields: ['product_name', 'material_name', 'version'],
    pageSize: 20,
  },

  actions: ['create', 'edit', 'delete'],

  formSections: [
    {
      title: i18n.t('ehs.material_msds.k24'),
      fields: [
        'material_id',
        'product_name',
        'version',
        'manufacturer',
        'emergency_phone',
        'hazard_no',
      ],
    },
    {
      title: i18n.t('ehs.material_msds.k25'),
      fields: ['hazard_identification', 'composition_info', 'physical_chemical_properties'],
    },
    {
      title: i18n.t('ehs.material_msds.k26'),
      fields: ['first_aid_measures', 'fire_fighting_measures', 'accidental_release_measures'],
    },
    {
      title: i18n.t('ehs.material_msds.k27'),
      fields: ['handling_and_storage', 'exposure_controls', 'reactivity_info', 'transport_info'],
    },
    {
      title: i18n.t('ehs.material_msds.k28'),
      fields: [
        'toxicological_info',
        'ecological_info',
        'disposal_considerations',
        'regulatory_info',
        'other_info',
      ],
    },
  ],
};

export default materialMsdsSchema;
