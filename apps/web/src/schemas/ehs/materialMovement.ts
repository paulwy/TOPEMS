import type { EntitySchema } from '@/schema-dsl';
import i18n from '@/i18n';
import { loadEhsHazardousMaterialOptions } from '@/schemas/dynamicLoaders';

/**
 * 危险品出入库流水（ehs.qa_ehs_stock_records）
 *
 * 与后端 `svc/ehs/src/modules/hazardous_material.rs` 的 `/hazardous-materials/movements`
 * 对齐：流水号 ST-YYYYMMDD-NNN 由服务端生成，危险品名称/单位随材料档案回填。
 */
export const materialMovementSchema: EntitySchema = {
  entity: 'ehsMaterialMovement',
  title: i18n.t('ehs.material_movement.k0'),
  description: i18n.t('ehs.material_movement.k1'),

  api: {
    module: 'ehs',
    resource: 'movements',
  },

  permissionResource: 'ehs:hazardous_material',

  dynamicOptions: [
    {
      field: 'material_id',
      queryKey: ['ehs', 'hazardousMaterials', 'forMovement'],
      loader: loadEhsHazardousMaterialOptions,
    },
  ],

  fields: [
    {
      name: 'record_no',
      label: i18n.t('ehs.material_movement.k2'),
      type: 'text',
      readonlyOnEdit: true,
      hideInForm: true,
      listWidth: 160,
      validation: [{ type: 'maxLength', value: 64 }],
    },
    {
      name: 'material_id',
      label: i18n.t('ehs.material_movement.k3'),
      type: 'select',
      required: true,
      showInList: false,
    },
    {
      name: 'material_name',
      label: i18n.t('ehs.material_movement.k4'),
      type: 'text',
      showInForm: false,
      readonlyOnEdit: true,
      listWidth: 160,
      validation: [{ type: 'maxLength', value: 256 }],
    },
    {
      name: 'record_type',
      label: i18n.t('ehs.material_movement.k5'),
      type: 'select',
      required: true,
      listWidth: 100,
      defaultValue: 'in',
      options: {
        type: 'static',
        options: [
          { value: 'in', label: i18n.t('ehs.material_movement.k16') },
          { value: 'out', label: i18n.t('ehs.material_movement.k17') },
          { value: 'transfer', label: i18n.t('ehs.material_movement.k18') },
          { value: 'return', label: i18n.t('ehs.material_movement.k19') },
          { value: 'scrap', label: i18n.t('ehs.material_movement.k20') },
        ],
      },
    },
    {
      name: 'quantity',
      label: i18n.t('ehs.material_movement.k6'),
      type: 'number',
      required: true,
      listWidth: 90,
      validation: [{ type: 'min', value: 0.0001 }],
    },
    {
      name: 'unit',
      label: i18n.t('ehs.material_movement.k7'),
      type: 'text',
      listWidth: 80,
      validation: [{ type: 'maxLength', value: 32 }],
    },
    {
      name: 'batch_no',
      label: i18n.t('ehs.material_movement.k8'),
      type: 'text',
      listWidth: 130,
      validation: [{ type: 'maxLength', value: 64 }],
    },
    {
      name: 'related_order',
      label: i18n.t('ehs.material_movement.k9'),
      type: 'text',
      showInList: false,
      validation: [{ type: 'maxLength', value: 64 }],
    },
    {
      name: 'operator',
      label: i18n.t('ehs.material_movement.k10'),
      type: 'text',
      listWidth: 110,
      validation: [{ type: 'maxLength', value: 64 }],
    },
    {
      name: 'operation_time',
      label: i18n.t('ehs.material_movement.k11'),
      type: 'datetime',
      listWidth: 160,
    },
    {
      name: 'from_location',
      label: i18n.t('ehs.material_movement.k12'),
      type: 'text',
      showInList: false,
      validation: [{ type: 'maxLength', value: 128 }],
    },
    {
      name: 'to_location',
      label: i18n.t('ehs.material_movement.k13'),
      type: 'text',
      showInList: false,
      validation: [{ type: 'maxLength', value: 128 }],
    },
    {
      name: 'recipient',
      label: i18n.t('ehs.material_movement.k14'),
      type: 'text',
      showInList: false,
      validation: [{ type: 'maxLength', value: 64 }],
    },
    {
      name: 'remarks',
      label: i18n.t('ehs.material_movement.k15'),
      type: 'textarea',
      showInList: false,
      validation: [{ type: 'maxLength', value: 512 }],
    },
  ],

  list: {
    searchFields: ['record_no', 'material_name', 'batch_no'],
    pageSize: 20,
    filters: [
      {
        id: 'record_type',
        label: i18n.t('ehs.material_movement.k5'),
        type: 'select',
        options: [
          { label: i18n.t('ehs.material_movement.k21'), value: 'all' },
          { label: i18n.t('ehs.material_movement.k16'), value: 'in' },
          { label: i18n.t('ehs.material_movement.k17'), value: 'out' },
          { label: i18n.t('ehs.material_movement.k18'), value: 'transfer' },
          { label: i18n.t('ehs.material_movement.k19'), value: 'return' },
          { label: i18n.t('ehs.material_movement.k20'), value: 'scrap' },
        ],
      },
    ],
  },

  actions: ['create', 'edit', 'delete'],

  formSections: [
    {
      title: i18n.t('ehs.material_movement.k22'),
      fields: ['material_id', 'record_type', 'quantity', 'unit', 'batch_no', 'related_order'],
    },
    {
      title: i18n.t('ehs.material_movement.k23'),
      fields: [
        'from_location',
        'to_location',
        'operator',
        'recipient',
        'operation_time',
        'remarks',
      ],
    },
  ],
};

export default materialMovementSchema;
