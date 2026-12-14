import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { renderWithProviders, screen, waitFor, fireEvent } from '@/__tests__/test-utils';

import LocationMessageDialog from '../LocationMessageDialog';

const sendLocationMessage = vi.fn();

vi.mock('@/api/im', () => ({
  imApi: {
    sendLocationMessage: (...args: unknown[]) => sendLocationMessage(...args),
  },
}));

const renderDialog = (onSent = vi.fn()) =>
  renderWithProviders(
    <LocationMessageDialog
      open
      chatId='room-a'
      onClose={vi.fn()}
      onSent={onSent}
    />
  );

describe('LocationMessageDialog', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    sendLocationMessage.mockResolvedValue({
      success: true,
      message: '',
      data: { message: { id: 'loc-1' }, geofence_alerts: [] },
    });
  });

  it('blocks empty coordinates without calling the endpoint', async () => {
    renderDialog();
    fireEvent.click(await screen.findByRole('button', { name: '发送' }));
    await waitFor(() => expect(screen.getByText('请填写有效的纬度与经度')).toBeInTheDocument());
    expect(sendLocationMessage).not.toHaveBeenCalled();
  });

  it('blocks out-of-range coordinates', async () => {
    renderDialog();
    fireEvent.change(await screen.findByLabelText('纬度（-90 ~ 90）'), {
      target: { value: '100' },
    });
    fireEvent.change(screen.getByLabelText('经度（-180 ~ 180）'), {
      target: { value: '114' },
    });
    fireEvent.click(screen.getByRole('button', { name: '发送' }));
    await waitFor(() =>
      expect(screen.getByText('纬度需在 -90~90、经度需在 -180~180 之间')).toBeInTheDocument()
    );
    expect(sendLocationMessage).not.toHaveBeenCalled();
  });

  it('sends a point message with optional place fields', async () => {
    const onSent = vi.fn();
    renderDialog(onSent);

    fireEvent.change(await screen.findByLabelText('地点名称（可选）'), {
      target: { value: '石家庄站' },
    });
    fireEvent.change(screen.getByLabelText('地址（可选）'), {
      target: { value: '桥西区' },
    });
    fireEvent.change(screen.getByLabelText('纬度（-90 ~ 90）'), {
      target: { value: '38.04' },
    });
    fireEvent.change(screen.getByLabelText('经度（-180 ~ 180）'), {
      target: { value: '114.51' },
    });
    fireEvent.click(screen.getByRole('button', { name: '发送' }));

    await waitFor(() => {
      expect(sendLocationMessage).toHaveBeenCalledWith({
        chat_id: 'room-a',
        location_type: 'point',
        coordinates: { lat: 38.04, lng: 114.51 },
        place_name: '石家庄站',
        address: '桥西区',
        description: undefined,
        map_provider: 'osm',
      });
    });
    expect(onSent).toHaveBeenCalled();
  });
});
