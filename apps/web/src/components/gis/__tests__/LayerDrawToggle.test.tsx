import { describe, it, expect, vi } from 'vitest';
import { render, screen, fireEvent } from '@testing-library/react';
import '@testing-library/jest-dom';

import LayerPanel from '../MapView/components/LayerPanel';
import LayerManager from '../modules/MapModule/LayerManager';

vi.mock('@/i18n', () => ({ default: { t: (k: string) => k } }));

const visibleLayers = { devices: true, pipelines: true, storage: true };

describe('GIS 绘制要素图层开关（真实受控）', () => {
  it('LayerPanel：checked 跟随 showDrawFeatures，点击触发切换', () => {
    const onToggle = vi.fn();
    render(
      <LayerPanel
        showLayerPanel={true}
        setShowLayerPanel={vi.fn()}
        visibleLayers={visibleLayers}
        toggleLayer={vi.fn()}
        drawFeaturesLength={2}
        showDrawFeatures={false}
        onToggleDrawFeatures={onToggle}
      />
    );
    const label = screen.getByText('gis.layer_panel.k3');
    fireEvent.click(label);
    expect(onToggle).toHaveBeenCalledTimes(1);
  });

  it('LayerManager：点击绘制要素开关走 onToggleDrawFeatures', () => {
    const onToggle = vi.fn();
    render(
      <LayerManager
        visibleLayers={visibleLayers}
        onToggleLayer={vi.fn()}
        showPanel={true}
        onTogglePanel={vi.fn()}
        drawFeaturesLength={3}
        showDrawFeatures={true}
        onToggleDrawFeatures={onToggle}
      />
    );
    const label = screen.getByText('gis.layer_manager.k3');
    fireEvent.click(label);
    expect(onToggle).toHaveBeenCalledTimes(1);
  });

  it('无绘制要素时不渲染该开关', () => {
    render(
      <LayerManager
        visibleLayers={visibleLayers}
        onToggleLayer={vi.fn()}
        showPanel={true}
        onTogglePanel={vi.fn()}
        drawFeaturesLength={0}
        showDrawFeatures={true}
        onToggleDrawFeatures={vi.fn()}
      />
    );
    expect(screen.queryByText('gis.layer_manager.k3')).toBeNull();
  });
});
