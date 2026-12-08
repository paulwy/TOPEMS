/**
 * IM · 发送位置消息对话框
 *
 * 对接 `POST /im/locations/message`（svc/communication/src/im_location.rs send_location_message）：
 * body `{chat_id, location_type, coordinates, place_name?, address?, description?, map_provider?}`，
 * 后端用 `parse_coordinates` 校验坐标，只认 {lat,lng} / {lat,lon} / {latitude,longitude}。
 *
 * 前端在这一层先做范围校验，并给出「使用当前位置」入口（浏览器 geolocation），
 * 避免用户手填一个必然被打回的值。没有集成地图 SDK，所以不画选点地图，只做坐标 + 地点文本。
 */
import React, { useState } from 'react';
import {
  Alert,
  Box,
  Button,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  TextField,
  Typography,
} from '@mui/material';
import { Locate, MapPin } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { imApi } from '@/api/im';
import { extractErrorMessage } from '@/utils/errors';

interface Props {
  open: boolean;
  chatId: string;
  onClose: () => void;
  onSent: () => void;
}

const emptyForm = {
  place_name: '',
  address: '',
  description: '',
  lat: '',
  lng: '',
};

const LocationMessageDialog: React.FC<Props> = ({ open, chatId, onClose, onSent }) => {
  const { t } = useTranslation('im');
  const [form, setForm] = useState(emptyForm);
  const [error, setError] = useState<string | null>(null);
  const [locating, setLocating] = useState(false);
  const [submitting, setSubmitting] = useState(false);

  const reset = () => {
    setForm(emptyForm);
    setError(null);
  };

  const handleClose = () => {
    reset();
    onClose();
  };

  const useCurrentPosition = () => {
    if (typeof navigator === 'undefined' || !navigator.geolocation) {
      setError(t('im.location_page.k10'));
      return;
    }
    setLocating(true);
    navigator.geolocation.getCurrentPosition(
      (pos) => {
        setForm((f) => ({
          ...f,
          lat: pos.coords.latitude.toFixed(6),
          lng: pos.coords.longitude.toFixed(6),
        }));
        setError(null);
        setLocating(false);
      },
      () => {
        setError(t('im.location_page.k11'));
        setLocating(false);
      },
      { enableHighAccuracy: true, timeout: 10000 }
    );
  };

  const handleSubmit = async () => {
    const lat = Number(form.lat);
    const lng = Number(form.lng);
    if (!form.lat.trim() || !form.lng.trim() || Number.isNaN(lat) || Number.isNaN(lng)) {
      setError(t('im.location_page.k12'));
      return;
    }
    if (lat < -90 || lat > 90 || lng < -180 || lng > 180) {
      setError(t('im.location_page.k13'));
      return;
    }
    setSubmitting(true);
    setError(null);
    try {
      const res = await imApi.sendLocationMessage({
        chat_id: chatId,
        location_type: 'point',
        coordinates: { lat, lng },
        place_name: form.place_name.trim() || undefined,
        address: form.address.trim() || undefined,
        description: form.description.trim() || undefined,
        map_provider: 'osm',
      });
      if (!res?.success) {
        setError(res?.message || t('im.location_page.k14'));
        return;
      }
      reset();
      onSent();
    } catch (err) {
      setError(extractErrorMessage(err));
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <Dialog
      open={open}
      onClose={handleClose}
      maxWidth='xs'
      fullWidth
    >
      <DialogTitle>{t('im.location_page.k0')}</DialogTitle>
      <DialogContent>
        <Typography
          variant='caption'
          color='text.secondary'
        >
          {t('im.location_page.k1')}
        </Typography>
        <TextField
          fullWidth
          size='small'
          label={t('im.location_page.k2')}
          value={form.place_name}
          onChange={(e) => setForm((f) => ({ ...f, place_name: e.target.value }))}
          sx={{ mt: 1 }}
        />
        <TextField
          fullWidth
          size='small'
          label={t('im.location_page.k3')}
          value={form.address}
          onChange={(e) => setForm((f) => ({ ...f, address: e.target.value }))}
          sx={{ mt: 2 }}
        />
        <Box sx={{ display: 'flex', gap: 1, mt: 2 }}>
          <TextField
            fullWidth
            size='small'
            label={t('im.location_page.k4')}
            value={form.lat}
            onChange={(e) => setForm((f) => ({ ...f, lat: e.target.value }))}
          />
          <TextField
            fullWidth
            size='small'
            label={t('im.location_page.k5')}
            value={form.lng}
            onChange={(e) => setForm((f) => ({ ...f, lng: e.target.value }))}
          />
        </Box>
        <Button
          size='small'
          startIcon={<Locate size={14} />}
          disabled={locating}
          onClick={useCurrentPosition}
          sx={{ mt: 1 }}
        >
          {t('im.location_page.k6')}
        </Button>
        <TextField
          fullWidth
          size='small'
          multiline
          minRows={2}
          label={t('im.location_page.k7')}
          value={form.description}
          onChange={(e) => setForm((f) => ({ ...f, description: e.target.value }))}
          sx={{ mt: 2 }}
        />
        {error && (
          <Alert
            severity='error'
            sx={{ mt: 2 }}
          >
            {error}
          </Alert>
        )}
      </DialogContent>
      <DialogActions>
        <Button onClick={handleClose}>{t('im.location_page.k8')}</Button>
        <Button
          variant='contained'
          startIcon={<MapPin size={14} />}
          disabled={submitting || !chatId}
          onClick={() => {
            void handleSubmit();
          }}
        >
          {t('im.location_page.k9')}
        </Button>
      </DialogActions>
    </Dialog>
  );
};

export default LocationMessageDialog;
