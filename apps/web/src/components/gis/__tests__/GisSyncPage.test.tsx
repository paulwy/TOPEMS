import type { ReactNode } from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, screen, fireEvent, waitFor } from '@testing-library/react';
import '@testing-library/jest-dom';

import GisSyncPage from '../GisSyncPage';

const { uploadEvidence, addNotification } = vi.hoisted(() => ({
  uploadEvidence: vi.fn(),
  addNotification: vi.fn(),
}));

vi.mock('@tanstack/react-query', () => ({
  useMutation: (options: {
    mutationFn: () => Promise<unknown>;
    onSuccess?: (data: unknown) => void;
    onError?: (error: unknown) => void;
  }) => ({
    isPending: false,
    mutate: () => {
      Promise.resolve()
        .then(() => options.mutationFn())
        .then((data) => options.onSuccess?.(data))
        .catch((error) => options.onError?.(error));
    },
  }),
}));

vi.mock('@/i18n', () => ({
  default: {
    t: (key: string) => key,
  },
}));

vi.mock('@/store', () => ({
  useNotificationStore: (selector: (state: unknown) => unknown) => selector({ addNotification }),
}));

vi.mock('@/api/gis/sync', () => ({
  syncApi: {
    uploadPositions: vi.fn(),
    uploadEvidence,
  },
}));

vi.mock('@/components/common', () => ({
  PageContainer: ({ children }: { children: ReactNode }) => <div>{children}</div>,
}));

const validEvidence = JSON.stringify([
  {
    local_id: 'local-1',
    title: '巡检照片',
    evidence_type: 'photo',
    position: { longitude: 116.391, latitude: 39.907 },
    recorded_by: '00000000-0000-0000-0000-000000000001',
    recorded_at: '2026-12-14T10:00:00Z',
  },
]);

describe('GisSyncPage 取证批量上传', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('recorded_by 不是 UUID 时在前端拦截，不调用上传接口', async () => {
    render(<GisSyncPage />);

    fireEvent.change(screen.getByLabelText('gis.sync_page.evidence_json'), {
      target: {
        value: JSON.stringify([
          {
            local_id: 'local-1',
            title: '巡检照片',
            evidence_type: 'photo',
            position: { longitude: 116.391, latitude: 39.907 },
            recorded_by: 'not-a-uuid',
            recorded_at: '2026-12-14T10:00:00Z',
          },
        ]),
      },
    });
    fireEvent.click(screen.getByRole('button', { name: 'gis.sync_page.upload_evidence' }));

    expect(
      await screen.findByText('gis.sync_page.evidence_recorded_by_invalid')
    ).toBeInTheDocument();
    expect(uploadEvidence).not.toHaveBeenCalled();
  });

  it('再次提交时清除上一批结果，避免旧结果与新错误同时展示', async () => {
    uploadEvidence.mockResolvedValue({
      success: true,
      data: {
        synced_evidence: [
          {
            local_id: 'local-1',
            server_id: 'server-1',
            success: true,
            error: null,
          },
        ],
        synced_positions: 0,
        errors: [],
      },
    });

    render(<GisSyncPage />);

    const evidenceInput = screen.getByLabelText('gis.sync_page.evidence_json');
    fireEvent.change(evidenceInput, { target: { value: validEvidence } });
    fireEvent.click(screen.getByRole('button', { name: 'gis.sync_page.upload_evidence' }));

    await waitFor(() => expect(screen.getByText('local-1')).toBeInTheDocument());
    expect(uploadEvidence).toHaveBeenCalledTimes(1);

    fireEvent.change(evidenceInput, { target: { value: '[]' } });
    fireEvent.click(screen.getByRole('button', { name: 'gis.sync_page.upload_evidence' }));

    await waitFor(() =>
      expect(screen.getByText('gis.sync_page.evidence_empty')).toBeInTheDocument()
    );
    expect(screen.queryByText('local-1')).not.toBeInTheDocument();
    expect(uploadEvidence).toHaveBeenCalledTimes(1);
  });
});
