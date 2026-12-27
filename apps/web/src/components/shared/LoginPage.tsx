import React, { useState } from 'react';
import { useMutation } from '@tanstack/react-query';
import { authApi } from '@/api/iam';
import { useAuth } from '@/hooks/useAuth';
import { useNavigate } from 'react-router-dom';
import { useForm } from 'react-hook-form';
import { z } from 'zod';
import { zodResolver } from '@hookform/resolvers/zod';
import { Eye, EyeOff, Lock, User, Shield, Fingerprint } from 'lucide-react';
import { isDevelopment } from '../../config/runtime';
import { useNotificationStore } from '../../store';
import { AUTH_PATHS } from '@/routes/auth';

import {
  Card as MuiCard,
  CardContent,
  Box,
  IconButton,
  Typography,
  TextField,
  Button,
  useTheme,
} from '@mui/material';
import i18n from '@/i18n';

import { ModeToggle } from '@/components/theme/ModeToggle';
import { designTokens } from '@/theme/tokens';
import { AuthPageTemplate } from '@/components/templates';

import { queryClient, QUERY_KEYS } from '@/lib/reactQuery';

const loginFormSchema = z.object({
  username: z
    .string()
    .min(2, { message: i18n.t('pages.login_page.2_0') })
    .max(20, { message: i18n.t('pages.login_page.20_1') })
    .regex(/^[a-zA-Z0-9_]+$/, { message: i18n.t('pages.login_page.username_invalid') }),
  password: z.string().min(6, { message: i18n.t('pages.login_page.6_3') }),
  email: z.string().optional(),
});

type LoginFormValues = z.infer<typeof loginFormSchema>;

interface LoginPageProps {
  onLogin?: () => void;
}

const LoginPage: React.FC<LoginPageProps> = ({}) => {
  const theme = useTheme();
  const navigate = useNavigate();
  const { login } = useAuth();
  const addNotification = useNotificationStore((state) => state.addNotification);

  const [isRegister, setIsRegister] = useState(false);
  const [showPassword, setShowPassword] = useState(false);

  const form = useForm<LoginFormValues>({
    resolver: zodResolver(loginFormSchema),
    defaultValues: {
      username: '',
      email: '',
      password: '',
    },
  });

  const loginMutation = useMutation({
    // 登录页自己弹提示（成功/失败各一条），关闭全局 mutation 通知，避免出现两条重复 toast
    meta: { skipGlobalMutationToast: true },
    mutationFn: async (values: LoginFormValues) => {
      return await login({
        username: values.username,
        password: values.password,
      });
    },
    onSuccess: (response) => {
      // S2 强制改密：登录成功且 must_change_password=true（初始密码用户）→ 跳转强制改密页
      const userInfo = (response as { data?: { user?: { must_change_password?: boolean } } }).data
        ?.user;
      if (userInfo?.must_change_password) {
        navigate(AUTH_PATHS.forceChangePassword, { replace: true });
        return;
      }
      queryClient.invalidateQueries({
        queryKey: QUERY_KEYS.AD_HOC.SHARED_ATTACHMENTS_BASE,
        exact: false,
        refetchType: 'active',
      });
      if (response.success) {
        addNotification({
          title: i18n.t('pages.login_page.k4'),
          message: i18n.t('pages.login_page.k5'),
          type: 'success',
        });
        const locationState = (window.history.state as { usr?: { from?: { pathname?: string } } })
          ?.usr;
        const from = locationState?.from?.pathname || '/dashboard';
        navigate(from, { replace: true });
      } else {
        addNotification({
          title: i18n.t('pages.login_page.k6'),
          message: (response.message as string) || i18n.t('pages.login_page.k7'),
          type: 'error',
        });
      }
    },
    onError: (err: unknown) => {
      // 优先展示后端文案（如「用户名或密码错误」），而不是 axios 的
      // "Request failed with status code 401"
      const serverMessage = (err as { response?: { data?: { message?: string } } })?.response?.data
        ?.message;
      const rawMessage = (err as { message?: string }).message;
      // 超时不把 "timeout of 60000ms exceeded" 直接丢给用户——换成可读提示
      const isTimeout =
        (err as { code?: string })?.code === 'ECONNABORTED' ||
        (rawMessage || '').toLowerCase().includes('timeout');
      const message = serverMessage
        ? serverMessage
        : isTimeout
          ? i18n.t('pages.login_page.login_timeout')
          : rawMessage || i18n.t('pages.login_page.k9');
      addNotification({
        title: i18n.t('pages.login_page.k8'),
        message,
        type: 'error',
      });
    },
  });

  const loading = loginMutation.isPending;

  const handleSubmit = async (values: LoginFormValues) => {
    if (isRegister) {
      try {
        await authApi.register({
          username: values.username,
          email: values.email || '',
          password: values.password,
        });
        addNotification({
          title: i18n.t('pages.login_page.k10'),
          message: i18n.t('pages.login_page.k11'),
          type: 'success',
        });
        setIsRegister(false);
      } catch (err) {
        addNotification({
          title: i18n.t('pages.login_page.k12'),
          message: err instanceof Error ? err.message : i18n.t('pages.login_page.k13'),
          type: 'error',
        });
      }
      return;
    }
    loginMutation.mutate(values);
  };

  return (
    <AuthPageTemplate
      backgroundGradient={`linear-gradient(135deg, ${theme.palette.secondary[400]} 0%, ${theme.palette.secondary.dark} 50%, ${theme.palette.pink[300]} 100%)`}
      maxWidth='100%'
    >
      <Box
        sx={{
          position: 'absolute',
          top: -100,
          right: -100,
          width: 300,
          height: 300,
          bgcolor: 'action.disabledBackground',
          borderRadius: '50%',
          filter: 'blur(60px)',
        }}
      />
      <Box
        sx={{
          position: 'absolute',
          bottom: -100,
          left: -100,
          width: 300,
          height: 300,
          bgcolor: 'action.disabledBackground',
          borderRadius: '50%',
          filter: 'blur(60px)',
        }}
      />

      <Box
        sx={{
          position: 'absolute',
          top: 20,
          left: 20,
          right: 20,
          display: 'flex',
          justifyContent: 'space-between',
          alignItems: 'center',
          zIndex: (theme) => theme.zIndex.contentLayer,
        }}
      >
        <Box sx={{ display: 'flex', alignItems: 'center', gap: 2 }}>
          <Box
            sx={{
              width: 40,
              height: 40,
              bgcolor: 'action.disabledBackground',
              borderRadius: 'lg',
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'center',
              backdropFilter: 'blur(10px)',
            }}
          >
            <Shield sx={{ width: 20, height: 20, color: 'common.white' }} />
          </Box>
          <Typography
            variant='h6'
            sx={{ color: 'common.white', fontWeight: 600 }}
          >
            TOPEMS
          </Typography>
        </Box>
        <ModeToggle />
      </Box>

      <MuiCard
        sx={{
          width: '100%',
          maxWidth: 400,
          mx: 2,
          bgcolor: 'background.paper',
          backdropFilter: 'blur(20px)',
          borderRadius: 'var(--radius-lg, 12px)',
          // 登录卡是页面里唯一的独立浮层，按 dialog 档，不用卡片面
          boxShadow: 'var(--elevation-dialog)',
          overflow: 'hidden',
          animation: 'fadeInUp 0.5s ease-out',
        }}
      >
        <Box
          sx={{
            background: `linear-gradient(135deg, ${theme.palette.secondary[400]} 0%, ${theme.palette.secondary.dark} 100%)`,
            padding: 4,
            textAlign: 'center',
          }}
        >
          <Box
            sx={{
              width: 72,
              height: 72,
              bgcolor: 'action.disabledBackground',
              borderRadius: '2xl',
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'center',
              margin: `0 auto ${designTokens.spacing.md}px`,
            }}
          >
            <Fingerprint sx={{ width: 36, height: 36, color: 'common.white' }} />
          </Box>
          <Typography
            variant='h4'
            component='h1'
            sx={{ fontWeight: 700, color: 'common.white' }}
          >
            {isRegister ? i18n.t('pages.login_page.k15') : i18n.t('pages.login_page.k14')}
          </Typography>
          <Typography
            variant='body2'
            sx={{ color: 'common.white', mt: 1 }}
          >
            {isRegister ? i18n.t('pages.login_page.k17') : i18n.t('pages.login_page.k16')}
          </Typography>
        </Box>

        <CardContent sx={{ padding: 4 }}>
          <form onSubmit={form.handleSubmit(handleSubmit)}>
            <Box sx={{ display: 'flex', flexDirection: 'column', gap: 3 }}>
              <TextField
                data-testid='login-username'
                autoComplete='username'
                label={i18n.t('pages.login_page.k18')}
                placeholder={i18n.t('pages.login_page.k19')}
                value={form.watch('username')}
                onChange={(e) => form.setValue('username', e.target.value)}
                error={!!form.formState.errors.username}
                helperText={form.formState.errors.username?.message as string}
                size='small'
                fullWidth
                slotProps={{
                  input: {
                    startAdornment: (
                      <Box
                        sx={{
                          display: 'flex',
                          alignItems: 'center',
                          mr: 2,
                          color: 'grey.400',
                        }}
                      >
                        <User sx={{ width: 18, height: 18 }} />
                      </Box>
                    ),
                  },
                }}
                sx={{
                  '& .MuiOutlinedInput-root': {
                    borderRadius: 'var(--radius-md, 8px)',
                    '&:hover fieldset': {
                      borderColor: 'primary.main',
                    },
                    '&.Mui-focused fieldset': {
                      borderColor: 'primary.main',
                      borderWidth: 2,
                    },
                  },
                }}
              />

              {isRegister && (
                <TextField
                  label={i18n.t('pages.login_page.k20')}
                  type='email'
                  placeholder={i18n.t('pages.login_page.k21')}
                  value={form.watch('email') || ''}
                  onChange={(e) => form.setValue('email', e.target.value)}
                  error={!!form.formState.errors.email}
                  helperText={form.formState.errors.email?.message as string}
                  size='small'
                  fullWidth
                  sx={{
                    '& .MuiOutlinedInput-root': {
                      borderRadius: 'var(--radius-md, 8px)',
                    },
                  }}
                />
              )}

              <TextField
                data-testid='login-password'
                label={i18n.t('pages.login_page.k22')}
                type={showPassword ? 'text' : 'password'}
                autoComplete='current-password'
                placeholder={i18n.t('pages.login_page.k23')}
                value={form.watch('password')}
                onChange={(e) => form.setValue('password', e.target.value)}
                error={!!form.formState.errors.password}
                helperText={form.formState.errors.password?.message as string}
                size='small'
                fullWidth
                slotProps={{
                  input: {
                    startAdornment: (
                      <Box
                        sx={{
                          display: 'flex',
                          alignItems: 'center',
                          mr: 2,
                          color: 'grey.400',
                        }}
                      >
                        <Lock sx={{ width: 18, height: 18 }} />
                      </Box>
                    ),
                    endAdornment: (
                      <IconButton
                        onClick={() => setShowPassword(!showPassword)}
                        sx={{ color: 'grey.400' }}
                        aria-label={i18n.t('pages.login_page.k24')}
                      >
                        {showPassword ? (
                          <EyeOff sx={{ width: 20, height: 20 }} />
                        ) : (
                          <Eye sx={{ width: 20, height: 20 }} />
                        )}
                      </IconButton>
                    ),
                  },
                }}
                sx={{
                  '& .MuiOutlinedInput-root': {
                    borderRadius: 'var(--radius-md, 8px)',
                    '&:hover fieldset': {
                      borderColor: 'primary.main',
                    },
                    '&.Mui-focused fieldset': {
                      borderColor: 'primary.main',
                      borderWidth: 2,
                    },
                  },
                }}
              />

              {isRegister && (
                <Box sx={{ display: 'flex', flexWrap: 'wrap', gap: 2 }}>
                  <Box sx={{ display: 'flex', alignItems: 'center', gap: 0.75 }}>
                    <Box
                      sx={{
                        width: 8,
                        height: 8,
                        borderRadius: '50%',
                        bgcolor: form.watch('password')?.match(/[a-z]/)
                          ? 'success.dark'
                          : 'grey.200',
                      }}
                    ></Box>
                    <Typography
                      variant='caption'
                      sx={{ color: 'text.secondary' }}
                    >
                      {i18n.t('pages.login_page.k0')}
                    </Typography>
                  </Box>
                  <Box sx={{ display: 'flex', alignItems: 'center', gap: 0.75 }}>
                    <Box
                      sx={{
                        width: 8,
                        height: 8,
                        borderRadius: '50%',
                        bgcolor: form.watch('password')?.match(/[A-Z]/)
                          ? 'success.dark'
                          : 'grey.200',
                      }}
                    ></Box>
                    <Typography
                      variant='caption'
                      sx={{ color: 'text.secondary' }}
                    >
                      {i18n.t('pages.login_page.k1')}
                    </Typography>
                  </Box>
                  <Box sx={{ display: 'flex', alignItems: 'center', gap: 0.75 }}>
                    <Box
                      sx={{
                        width: 8,
                        height: 8,
                        borderRadius: '50%',
                        bgcolor: form.watch('password')?.match(/[0-9]/)
                          ? 'success.dark'
                          : 'grey.200',
                      }}
                    ></Box>
                    <Typography
                      variant='caption'
                      sx={{ color: 'text.secondary' }}
                    >
                      {i18n.t('pages.login_page.k2')}
                    </Typography>
                  </Box>
                  <Box sx={{ display: 'flex', alignItems: 'center', gap: 0.75 }}>
                    <Box
                      sx={{
                        width: 8,
                        height: 8,
                        borderRadius: '50%',
                        bgcolor: form.watch('password')?.match(/[^a-zA-Z0-9]/)
                          ? 'success.dark'
                          : 'grey.200',
                      }}
                    ></Box>
                    <Typography
                      variant='caption'
                      sx={{ color: 'text.secondary' }}
                    >
                      {i18n.t('pages.login_page.k3')}
                    </Typography>
                  </Box>
                </Box>
              )}

              {!isRegister && (
                <Box
                  sx={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}
                >
                  <Button
                    type='button'
                    onClick={() => navigate(AUTH_PATHS.forgotPassword)}
                    sx={{
                      color: theme.palette.secondary[600],
                      '&:hover': { color: theme.palette.secondary[700] },
                      fontSize: designTokens.typography.fontSize.scale['0.875rem'],
                      background: 'transparent',
                      fontWeight: 500,
                      padding: 0,
                      minWidth: 'auto',
                    }}
                  >
                    {i18n.t('pages.login_page.forgot_password')}
                  </Button>
                </Box>
              )}

              <Button
                data-testid='login-submit'
                type='submit'
                variant='contained'
                sx={{
                  width: '100%',
                  height: 48,
                  borderRadius: 'var(--radius-md, 8px)',
                  fontWeight: 600,
                  background: `linear-gradient(135deg, ${theme.palette.secondary[500]} 0%, ${theme.palette.secondary.dark} 100%)`,
                  '&:hover': {
                    background: `linear-gradient(135deg, ${theme.palette.secondary[600]} 0%, ${theme.palette.secondary[800]} 100%)`,
                  },
                  '&:disabled': {
                    bgcolor: 'action.disabledBackground',
                  },
                }}
                disabled={loading}
              >
                {loading
                  ? i18n.t('pages.login_page.signing_in')
                  : isRegister
                    ? i18n.t('pages.login_page.k26')
                    : i18n.t('pages.login_page.k25')}
              </Button>
            </Box>
          </form>

          <Box sx={{ mt: 3, textAlign: 'center' }}>
            <Button
              type='button'
              onClick={() => setIsRegister(!isRegister)}
              sx={{
                color: theme.palette.secondary[600],
                '&:hover': { color: theme.palette.secondary[700] },
                fontSize: designTokens.typography.fontSize.scale['0.875rem'],
                background: 'transparent',
                fontWeight: 500,
              }}
            >
              {isRegister ? i18n.t('pages.login_page.k28') : i18n.t('pages.login_page.k27')}
            </Button>
          </Box>

          {isDevelopment() && (
            <Box sx={{ mt: 3, pt: 3, borderTop: '1px solid var(--divider)' }}>
              <Typography
                variant='caption'
                sx={{ color: 'text.secondary', textAlign: 'center', display: 'block' }}
              >
                {i18n.t('pages.login_page.k5')}: admin / user (password: generated by
                provision-env.sh --with-admin)
              </Typography>
            </Box>
          )}
        </CardContent>
      </MuiCard>

      <style>{`
        @keyframes fadeInUp {
          from {
            opacity: 0;
            transform: translateY(20px);
          }
          to {
            opacity: 1;
            transform: translateY(0);
          }
        }
      `}</style>
    </AuthPageTemplate>
  );
};

export default LoginPage;
