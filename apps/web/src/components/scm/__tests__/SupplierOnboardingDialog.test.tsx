import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';

import SupplierOnboardingDialog from '@/components/scm/SupplierOnboardingDialog';

const { readyFixture, conflictFixture, linkedFixture, materializeMock, refetchMock, addNotificationMock } =
  vi.hoisted(() => ({
    readyFixture: {
      admission: {
        id: 'adm-t61',
        admissionNo: 'SA-DEMO-T61',
        supplierName: '河北恒力精密机械有限公司',
        shortName: '恒力精密',
        contactPerson: '李国强',
        contactPhone: '0311-85512366',
        contactEmail: 'li.gq@hengli-demo.cn',
        address: '河北省石家庄市高新区湘江道 189 号',
        taxRegistration: '91130101MA0DEMO61X',
        businessLicense: 'BL-T61',
        legalRepresentative: '李国强',
        supplierCategory: 'direct_material',
        riskLevel: 'low',
        status: 'approved',
        applicant: 'admin',
        approvedAt: '2026-11-30T08:00:00Z',
        remarks: 'T61 准入建档演示单',
      },
      proposed: {
        code: 'SUP-ONB-0001',
        name: '河北恒力精密机械有限公司',
        legalName: '恒力精密',
        category: 'direct_material',
        status: 'active',
        riskLevel: 'low',
        taxId: '91130101MA0DEMO61X',
        address: '河北省石家庄市高新区湘江道 189 号',
        contactPerson: '李国强',
        phone: '0311-85512366',
        email: 'li.gq@hengli-demo.cn',
        remarks: '由供应商准入 SA-DEMO-T61 建档',
      },
      alreadyMaterialized: false,
      supplier: null,
      conflicts: [],
      canMaterialize: true,
      blockReason: null,
    },
    conflictFixture: {
      admission: {
        id: 'adm-t61c',
        admissionNo: 'SA-DEMO-T61C',
        supplierName: '河北恒力精密机械有限公司',
        shortName: '恒力精密',
        contactPerson: '李国强',
        contactPhone: '0311-85512366',
        contactEmail: null,
        address: null,
        taxRegistration: '91130101MA0DEMO61X',
        businessLicense: null,
        legalRepresentative: null,
        supplierCategory: 'direct_material',
        riskLevel: 'low',
        status: 'approved',
        applicant: 'admin',
        approvedAt: '2026-11-30T08:00:00Z',
        remarks: null,
      },
      proposed: {
        code: 'SUP-ONB-0002',
        name: '河北恒力精密机械有限公司',
        legalName: '恒力精密',
        category: 'direct_material',
        status: 'active',
        riskLevel: 'low',
        taxId: '91130101MA0DEMO61X',
        address: null,
        contactPerson: '李国强',
        phone: '0311-85512366',
        email: null,
        remarks: null,
      },
      alreadyMaterialized: false,
      supplier: null,
      conflicts: [
        {
          supplierId: 'sup-existing-1',
          supplierCode: 'SUP-EXIST-01',
          supplierName: '河北恒力精密机械有限公司',
          reason: 'same_name',
        },
      ],
      canMaterialize: true,
      blockReason: null,
    },
    linkedFixture: {
      admission: {
        id: 'adm-t61d',
        admissionNo: 'SA-DEMO-T61D',
        supplierName: '河北恒力精密机械有限公司',
        shortName: null,
        contactPerson: null,
        contactPhone: null,
        contactEmail: null,
        address: null,
        taxRegistration: null,
        businessLicense: null,
        legalRepresentative: null,
        supplierCategory: null,
        riskLevel: 'low',
        status: 'active',
        applicant: 'admin',
        approvedAt: '2026-11-30T08:00:00Z',
        remarks: null,
      },
      proposed: {
        code: 'SUP-ONB-0003',
        name: '河北恒力精密机械有限公司',
        legalName: null,
        category: null,
        status: 'active',
        riskLevel: 'low',
        taxId: null,
        address: null,
        contactPerson: null,
        phone: null,
        email: null,
        remarks: null,
      },
      alreadyMaterialized: true,
      supplier: {
        id: 'sup-linked-9',
        code: 'SUP-ONB-0009',
        name: '河北恒力精密机械有限公司',
        status: 'active',
      },
      conflicts: [],
      canMaterialize: false,
      blockReason: '该准入单已建过供应商档案',
    },
    materializeMock: vi.fn(),
    refetchMock: vi.fn(),
    addNotificationMock: vi.fn(),
  }));

let currentProfile: any = readyFixture;

vi.mock('@/api/scm', () => ({
  scmApi: {
    supplierOnboarding: {
      profile: vi.fn().mockImplementation(async () => ({ success: true, data: currentProfile })),
      materialize: materializeMock,
    },
  },
}));

vi.mock('@/store/notificationStore', () => ({
  useNotificationStore: () => ({ addNotification: addNotificationMock }),
}));

vi.mock('@/lib/reactQuery', () => ({
  QUERY_KEYS: { SCM: { OVERVIEW: ['scm', 'overview'] } },
}));

vi.mock('@tanstack/react-query', () => ({
  useQuery: () => ({
    data: currentProfile,
    isLoading: false,
    isError: false,
    isFetching: false,
    refetch: refetchMock,
  }),
  useQueryClient: () => ({
    invalidateQueries: vi.fn().mockResolvedValue(undefined),
  }),
}));

describe('SupplierOnboardingDialog', () => {
  beforeEach(() => {
    currentProfile = readyFixture;
    materializeMock.mockReset();
    materializeMock.mockResolvedValue({
      success: true,
      data: {
        created: true,
        linkedExisting: false,
        admissionId: 'adm-t61',
        admissionNo: 'SA-DEMO-T61',
        supplier: { id: 'sup-new', code: 'SUP-ONB-0001', name: '河北恒力精密机械有限公司', status: 'active' },
        message: '已为河北恒力精密机械有限公司建立供应商档案 SUP-ONB-0001',
      },
    });
    addNotificationMock.mockClear();
  });

  it('展示准入资料与拟建档案，确认后按准入单建档', async () => {
    render(
      <SupplierOnboardingDialog open admissionId='adm-t61' onClose={() => {}} />
    );

    expect(await screen.findByText('SA-DEMO-T61')).toBeTruthy();
    expect(screen.getAllByText('河北恒力精密机械有限公司').length).toBeGreaterThan(0);
    expect(screen.getByText('SUP-ONB-0001')).toBeTruthy();

    const confirm = screen.getByRole('button', { name: '建供应商档案' });
    await userEvent.click(confirm);

    await waitFor(() => expect(materializeMock).toHaveBeenCalledTimes(1));
    expect(materializeMock.mock.calls[0][0]).toBe('adm-t61');
    expect(materializeMock.mock.calls[0][1]).toEqual({});
  });

  it('同名冲突时提示并允许关联已有供应商', async () => {
    currentProfile = conflictFixture;
    render(
      <SupplierOnboardingDialog open admissionId='adm-t61c' onClose={() => {}} />
    );

    expect(await screen.findByText(/可能重复的主数据/)).toBeTruthy();
    expect(screen.getByText('同名')).toBeTruthy();

    const link = screen.getByRole('button', { name: '关联已有' });
    await userEvent.click(link);

    await waitFor(() => expect(materializeMock).toHaveBeenCalledTimes(1));
    expect(materializeMock.mock.calls[0][0]).toBe('adm-t61c');
    expect(materializeMock.mock.calls[0][1]).toEqual({ existingSupplierId: 'sup-existing-1' });
  });

  it('已建档的准入单不再允许重复建档', async () => {
    currentProfile = linkedFixture;
    render(
      <SupplierOnboardingDialog open admissionId='adm-t61d' onClose={() => {}} />
    );

    expect(await screen.findByText(/该准入单已建过供应商档案/)).toBeTruthy();
    const confirm = screen.getByRole('button', { name: '建供应商档案' }) as HTMLButtonElement;
    expect(confirm.disabled).toBe(true);
  });
});
