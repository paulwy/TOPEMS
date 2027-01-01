import React, { useEffect, useState } from 'react';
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
import type { InviteMemberResult } from '@/api/tenant/types';
import i18n from '@/i18n';
import { logger } from '@/utils/logger';

interface InviteCredentialDialogProps {
  open: boolean;
  result: InviteMemberResult | null;
  onClose: () => void;
}

/**
 * 邀请成员后的一次性凭据展示。
 *
 * 后端 `POST /tenant/{id}/users/invite` 现在会真正建号：
 * - `account_created=true`：返回 `username` + `initial_password`，口令只出现这一次，
 *   关闭弹窗后无法再取（要重置只能走平台重置密码）；
 * - `account_created=false`：邮箱已有账号，只挂载成员关系，口令不变。
 */
const InviteCredentialDialog: React.FC<InviteCredentialDialogProps> = ({
  open,
  result,
  onClose,
}) => {
  const [copied, setCopied] = useState(false);

  useEffect(() => {
    if (open) setCopied(false);
  }, [open]);

  if (!result) return null;

  const credential = result.initial_password
    ? `${result.username} / ${result.initial_password}`
    : result.username;

  const handleCopy = async () => {
    try {
      await navigator.clipboard.writeText(credential);
      setCopied(true);
    } catch (error) {
      logger.error('Failed to copy invite credential:', error);
      setCopied(false);
    }
  };

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth='sm'
      fullWidth
    >
      <DialogTitle>{i18n.t('pages.tenant_detail_page.invite_cred_title')}</DialogTitle>
      <DialogContent>
        <Box sx={{ pt: 2, display: 'flex', flexDirection: 'column', gap: 2 }}>
          {result.account_created ? (
            <>
              <Alert severity='warning'>
                {i18n.t('pages.tenant_detail_page.invite_cred_hint')}
              </Alert>
              <TextField
                label={i18n.t('pages.tenant_detail_page.invite_cred_username')}
                value={result.username}
                fullWidth
                slotProps={{ input: { readOnly: true } }}
              />
              <TextField
                label={i18n.t('pages.tenant_detail_page.invite_cred_password')}
                value={result.initial_password ?? ''}
                fullWidth
                slotProps={{ input: { readOnly: true } }}
              />
            </>
          ) : (
            <Alert severity='info'>{i18n.t('pages.tenant_detail_page.invite_cred_existing')}</Alert>
          )}
          <Typography
            variant='body2'
            color='text.secondary'
          >
            {result.email}
          </Typography>
        </Box>
      </DialogContent>
      <DialogActions>
        {result.account_created && (
          <Button onClick={handleCopy}>
            {copied
              ? i18n.t('pages.tenant_detail_page.invite_cred_copied')
              : i18n.t('pages.tenant_detail_page.invite_cred_copy')}
          </Button>
        )}
        <Button
          variant='contained'
          onClick={onClose}
        >
          {i18n.t('pages.tenant_detail_page.invite_cred_close')}
        </Button>
      </DialogActions>
    </Dialog>
  );
};

export default InviteCredentialDialog;
