import { designTokens } from '@topems/tokens';
import React, { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Package, FileText, Tag, DollarSign, Send, CheckCircle, Loader2, Info } from 'lucide-react';
import {
  Box,
  Typography,
  Button,
  TextField,
  Card,
  CardContent,
  Chip,
  Alert,
  Switch,
  FormControlLabel,
  Grid,
  InputAdornment,
} from '@mui/material';
import { WizardPageTemplate, type WizardStep } from '@/components/templates';
import { useNotificationStore } from '@/store';
import { extractErrorMessage } from '@/utils/errors';
import { pluginApi } from '@/api/plugin/plugin';
import {
  STEP0_FIELDS,
  STEP1_FIELDS,
  buildUploadPluginPayload,
  emptyPluginUploadForm,
  type PluginUploadField,
  type PluginUploadForm,
} from './pluginUploadForm';

const PluginUploadPage: React.FC = () => {
  const { t } = useTranslation();
  const addNotification = useNotificationStore((state) => state.addNotification);

  const [activeStep, setActiveStep] = useState(0);
  const [isSubmitting, setIsSubmitting] = useState(false);

  const [formData, setFormData] = useState<PluginUploadForm>(emptyPluginUploadForm);
  /** 提交失败的后端原文：留在页面上，不前进到「成功」步 */
  const [submitError, setSubmitError] = useState<string | null>(null);
  /** 最近一次真实创建出来的插件 code（成功页展示，明确是草稿） */
  const [createdCode, setCreatedCode] = useState<string | null>(null);

  const [errors, setErrors] = useState<Record<string, string>>({});

  const handleChange = (field: keyof PluginUploadForm, value: string | boolean) => {
    setFormData((prev) => ({ ...prev, [field]: value }));
    if (errors[field]) {
      setErrors((prev) => {
        const newErrors = { ...prev };
        delete newErrors[field];
        return newErrors;
      });
    }
  };

  const validateStep = (step: number): boolean => {
    const built = buildUploadPluginPayload(formData);
    if (built.ok) {
      setErrors({});
      return true;
    }
    const scope: PluginUploadField[] = step === 0 ? STEP0_FIELDS : step === 1 ? STEP1_FIELDS : [];
    const next: Record<string, string> = {};
    for (const issue of built.issues) {
      if (scope.includes(issue.field)) next[issue.field] = t(issue.key);
    }
    setErrors(next);
    return Object.keys(next).length === 0;
  };

  const handleNext = () => {
    if (validateStep(activeStep)) {
      setActiveStep((prev) => prev + 1);
    }
  };

  const handleBack = () => {
    setActiveStep((prev) => prev - 1);
  };

  /**
   * 提交：真调 `POST /api/plugin/dev/plugins`（后端只插 `core.core_plugins`
   * 元数据、`is_published=false`）。这里此前是 `setTimeout(2000)` 后直接跳成功页，
   * 插件从未落库。失败时把后端原文留在页面上并停在第 2 步，不伪装成功。
   */
  const handleSubmit = async () => {
    const built = buildUploadPluginPayload(formData);
    if (!built.ok) {
      const next: Record<string, string> = {};
      for (const issue of built.issues) next[issue.field] = t(issue.key);
      setErrors(next);
      setActiveStep(
        built.issues.some((issue) => STEP0_FIELDS.includes(issue.field))
          ? 0
          : STEP1_FIELDS.includes(built.issues[0].field)
            ? 1
            : 2
      );
      return;
    }

    setIsSubmitting(true);
    setSubmitError(null);
    try {
      const response = await pluginApi.uploadPlugin(
        built.payload as unknown as Record<string, unknown>
      );
      if (!response.success) {
        throw new Error(
          response.message || t('plugin.upload_page.notification.submit_failed_message')
        );
      }
      setErrors({});
      setCreatedCode(built.payload.code);
      addNotification({
        title: t('plugin.upload_page.notification.submit_success_title'),
        message: t('plugin.upload_page.notification.submit_success_message', {
          name: built.payload.name,
        }),
        type: 'success',
      });
      setActiveStep(3);
    } catch (err) {
      const message = extractErrorMessage(
        err,
        t('plugin.upload_page.notification.submit_failed_message')
      );
      setSubmitError(message);
      addNotification({
        title: t('plugin.upload_page.notification.submit_failed_title'),
        message,
        type: 'error',
      });
    } finally {
      setIsSubmitting(false);
    }
  };

  const steps = [
    t('plugin.upload_page.step.basic'),
    t('plugin.upload_page.step.config'),
    t('plugin.upload_page.step.upload'),
    t('plugin.upload_page.step.submit'),
  ];

  const categories = [
    { value: 'finance', label: t('plugin.category.finance') },
    { value: 'hr', label: t('plugin.category.hr') },
    { value: 'manufacturing', label: t('plugin.category.manufacturing') },
    { value: 'quality', label: t('plugin.category.quality') },
    { value: 'supply', label: t('plugin.category.supply') },
    { value: 'crm', label: t('plugin.category.crm') },
    { value: 'project', label: t('plugin.category.project') },
  ];

  const wizardSteps: WizardStep[] = [
    { id: 'basic', label: steps[0], component: null },
    { id: 'config', label: steps[1], component: null },
    { id: 'upload', label: steps[2], component: null },
    { id: 'submit', label: steps[3], component: null },
  ];

  const handleStepChange = (stepIndex: number) => {
    if (stepIndex <= activeStep) {
      setActiveStep(stepIndex);
    }
  };

  return (
    <WizardPageTemplate
      title={t('plugin.upload_page.title')}
      subtitle={t('plugin.upload_page.subtitle')}
      steps={wizardSteps}
      currentStep={activeStep}
      onStepChange={handleStepChange}
      showNavigation={false}
      maxWidth='lg'
      loading={isSubmitting}
    >
      <Card>
        <CardContent sx={{ p: 4 }}>
          {activeStep === 0 && (
            <Box>
              <Typography
                variant='h6'
                sx={{ fontWeight: 'bold', mb: 3 }}
              >
                {t('plugin.upload_page.section.basic_info')}
              </Typography>

              <Grid
                container
                spacing={3}
              >
                <Grid size={{ xs: 12, md: 6 }}>
                  <TextField
                    fullWidth
                    label={t('plugin.upload_page.form.name')}
                    value={formData.name}
                    onChange={(e) => handleChange('name', e.target.value)}
                    error={!!errors.name}
                    helperText={errors.name || t('plugin.upload_page.helper.name')}
                    required
                  />
                </Grid>
                <Grid size={{ xs: 12, md: 6 }}>
                  <TextField
                    fullWidth
                    label={t('plugin.upload_page.form.code')}
                    value={formData.code}
                    onChange={(e) => handleChange('code', e.target.value.toLowerCase())}
                    error={!!errors.code}
                    helperText={errors.code || t('plugin.upload_page.helper.code')}
                    required
                    slotProps={{
                      input: {
                        startAdornment: (
                          <InputAdornment position='start'>
                            <Package sx={{ width: 18, height: 18, color: 'text.secondary' }} />
                          </InputAdornment>
                        ),
                      },
                    }}
                  />
                </Grid>
                <Grid size={{ xs: 12, md: 6 }}>
                  <TextField
                    fullWidth
                    label={t('plugin.upload_page.form.version')}
                    value={formData.version}
                    onChange={(e) => handleChange('version', e.target.value)}
                    error={!!errors.version}
                    helperText={errors.version || t('plugin.upload_page.helper.version')}
                    required
                    slotProps={{
                      input: {
                        startAdornment: (
                          <InputAdornment position='start'>
                            <Tag sx={{ width: 18, height: 18, color: 'text.secondary' }} />
                          </InputAdornment>
                        ),
                      },
                    }}
                  />
                </Grid>
                <Grid size={{ xs: 12, md: 6 }}>
                  <TextField
                    fullWidth
                    select
                    label={t('plugin.upload_page.form.category')}
                    value={formData.category}
                    onChange={(e) => handleChange('category', e.target.value)}
                    error={!!errors.category}
                    helperText={errors.category}
                    required
                  >
                    {categories.map((cat) => (
                      <option
                        key={cat.value}
                        value={cat.value}
                      >
                        {cat.label}
                      </option>
                    ))}
                  </TextField>
                </Grid>
                <Grid size={{ xs: 12 }}>
                  <TextField
                    fullWidth
                    label={t('plugin.upload_page.form.description')}
                    value={formData.description}
                    onChange={(e) => handleChange('description', e.target.value)}
                    error={!!errors.description}
                    helperText={errors.description || t('plugin.upload_page.helper.description')}
                    required
                    multiline
                    rows={4}
                    slotProps={{
                      input: {
                        startAdornment: (
                          <InputAdornment
                            position='start'
                            sx={{ alignSelf: 'flex-start', mt: 1 }}
                          >
                            <FileText sx={{ width: 18, height: 18, color: 'text.secondary' }} />
                          </InputAdornment>
                        ),
                      },
                    }}
                  />
                </Grid>
                <Grid size={{ xs: 12, md: 6 }}>
                  <TextField
                    fullWidth
                    label={t('plugin.upload_page.form.tags')}
                    value={formData.tags}
                    onChange={(e) => handleChange('tags', e.target.value)}
                    helperText={t('plugin.upload_page.helper.tags')}
                    slotProps={{
                      input: {
                        startAdornment: (
                          <InputAdornment position='start'>
                            <Tag sx={{ width: 18, height: 18, color: 'text.secondary' }} />
                          </InputAdornment>
                        ),
                      },
                    }}
                  />
                </Grid>
                <Grid size={{ xs: 12, md: 6 }}>
                  <TextField
                    fullWidth
                    select
                    label={t('plugin.upload_page.form.plugin_type')}
                    value={formData.pluginType}
                    onChange={(e) => handleChange('pluginType', e.target.value)}
                  >
                    <option value='core'>{t('plugin.plugin_type.core')}</option>
                    <option value='business'>{t('plugin.plugin_type.business')}</option>
                  </TextField>
                </Grid>
              </Grid>
            </Box>
          )}

          {activeStep === 1 && (
            <Box>
              <Typography
                variant='h6'
                sx={{ fontWeight: 'bold', mb: 3 }}
              >
                {t('plugin.upload_page.section.plugin_config')}
              </Typography>

              <Grid
                container
                spacing={3}
              >
                <Grid size={{ xs: 12, md: 6 }}>
                  <TextField
                    fullWidth
                    label={t('plugin.upload_page.form.author')}
                    value={formData.author}
                    onChange={(e) => handleChange('author', e.target.value)}
                    error={!!errors.author}
                    helperText={errors.author}
                    required
                  />
                </Grid>
                <Grid size={{ xs: 12, md: 6 }}>
                  <TextField
                    fullWidth
                    label={t('plugin.upload_page.form.website')}
                    value={formData.website}
                    onChange={(e) => handleChange('website', e.target.value)}
                    helperText={t('plugin.upload_page.helper.website')}
                  />
                </Grid>
                <Grid size={{ xs: 12, md: 6 }}>
                  <Box sx={{ display: 'flex', alignItems: 'center', gap: 2 }}>
                    <FormControlLabel
                      control={
                        <Switch
                          checked={formData.isFree}
                          onChange={(e) => handleChange('isFree', e.target.checked)}
                        />
                      }
                      label={t('plugin.upload_page.form.is_free')}
                    />
                  </Box>
                  {!formData.isFree && (
                    <TextField
                      fullWidth
                      label={t('plugin.upload_page.form.price')}
                      type='number'
                      value={formData.price}
                      onChange={(e) => handleChange('price', e.target.value)}
                      error={!!errors.price}
                      helperText={errors.price}
                      sx={{ mt: 2 }}
                      slotProps={{
                        input: {
                          startAdornment: (
                            <InputAdornment position='start'>
                              <DollarSign sx={{ width: 18, height: 18, color: 'text.secondary' }} />
                            </InputAdornment>
                          ),
                        },
                      }}
                    />
                  )}
                </Grid>
              </Grid>
            </Box>
          )}

          {activeStep === 2 && (
            <Box>
              <Typography
                variant='h6'
                sx={{ fontWeight: 'bold', mb: 3 }}
              >
                {t('plugin.upload_page.section.upload_files')}
              </Typography>

              {/* 这里此前是两张「点击/拖拽上传」外观的静态卡片：没有 input、
                  没有 onChange、点了没反应，提交也只是 setTimeout 假成功。
                  插件包与截图的文件、版本记录走版本发布流程（`POST /dev/plugins/{code}/versions`
                  带 download_url / checksum / file_size），本页只创建元数据草稿。 */}
              <Alert
                severity='info'
                icon={<Info sx={{ width: 18, height: 18 }} />}
                sx={{ mb: 3 }}
              >
                {t('plugin.upload_page.upload.not_supported_here')}
              </Alert>

              <Typography
                variant='subtitle2'
                sx={{ mb: 2, fontWeight: 'medium' }}
              >
                {t('plugin.upload_page.section.preview')}
              </Typography>
              <Card variant='outlined'>
                <CardContent>
                  <Box sx={{ display: 'flex', alignItems: 'center', gap: 2, mb: 2 }}>
                    <Box
                      sx={{
                        width: 56,
                        height: 56,
                        borderRadius: 'var(--radius-lg, 12px)',
                        background: `linear-gradient(135deg, ${designTokens.colors.primary.light} 0%, ${designTokens.colors.primary.main} 100%)`,
                        display: 'flex',
                        alignItems: 'center',
                        justifyContent: 'center',
                      }}
                    >
                      <Package
                        sx={{
                          width: 28,
                          height: 28,
                          color: 'common.white',
                        }}
                      />
                    </Box>
                    <Box>
                      <Typography
                        variant='h6'
                        sx={{ fontWeight: 'bold' }}
                      >
                        {formData.name || t('plugin.upload_page.preview.name_placeholder')}
                      </Typography>
                      <Typography
                        variant='body2'
                        color='textSecondary'
                      >
                        v{formData.version} ·{' '}
                        {formData.author || t('plugin.upload_page.preview.author_placeholder')}
                      </Typography>
                    </Box>
                    <Box sx={{ flexGrow: 1 }} />
                    <Chip
                      label={
                        categories.find((c) => c.value === formData.category)?.label ||
                        t('plugin.upload_page.preview.category_placeholder')
                      }
                      size='small'
                    />
                  </Box>
                  <Typography
                    variant='body2'
                    color='textSecondary'
                  >
                    {formData.description ||
                      t('plugin.upload_page.preview.description_placeholder')}
                  </Typography>
                </CardContent>
              </Card>

              {submitError && (
                <Alert
                  severity='error'
                  sx={{ mt: 3 }}
                  role='alert'
                >
                  {submitError}
                </Alert>
              )}
            </Box>
          )}

          {activeStep === 3 && (
            <Box sx={{ textAlign: 'center', py: 8 }}>
              <CheckCircle
                sx={{ width: 64, height: 64, color: 'success.700', mx: 'auto', mb: 3 }}
              />
              <Typography
                variant='h5'
                sx={{ fontWeight: 'bold', mb: 2 }}
              >
                {t('plugin.upload_page.success.title')}
              </Typography>
              <Typography
                variant='body1'
                color='textSecondary'
                sx={{ mb: 2 }}
              >
                {t('plugin.upload_page.success.message', { name: formData.name })}
              </Typography>
              {createdCode && (
                <Typography
                  variant='body2'
                  color='textSecondary'
                  sx={{ mb: 4, fontFamily: 'monospace' }}
                >
                  {t('plugin.upload_page.success.code', { code: createdCode })}
                </Typography>
              )}
              <Button
                variant='contained'
                onClick={() => {
                  setActiveStep(0);
                  setErrors({});
                  setSubmitError(null);
                  setCreatedCode(null);
                  setFormData(emptyPluginUploadForm());
                }}
              >
                {t('plugin.action.continue_publish')}
              </Button>
            </Box>
          )}

          {activeStep < 3 && (
            <Box sx={{ display: 'flex', justifyContent: 'space-between', mt: 6 }}>
              <Button
                disabled={activeStep === 0}
                onClick={handleBack}
              >
                {t('plugin.action.back')}
              </Button>
              <Box>
                {activeStep < 2 && (
                  <Button
                    variant='contained'
                    onClick={handleNext}
                  >
                    {t('plugin.action.next')}
                  </Button>
                )}
                {activeStep === 2 && (
                  <Button
                    variant='contained'
                    onClick={handleSubmit}
                    disabled={isSubmitting}
                    startIcon={
                      isSubmitting ? (
                        <Loader2
                          sx={{
                            width: 18,
                            height: 18,
                            animation: 'spin var(--motion-spin) linear infinite',
                          }}
                        />
                      ) : (
                        <Send sx={{ width: 18, height: 18 }} />
                      )
                    }
                  >
                    {isSubmitting ? t('plugin.common.submitting') : t('plugin.action.submit')}
                  </Button>
                )}
              </Box>
            </Box>
          )}
        </CardContent>
      </Card>
    </WizardPageTemplate>
  );
};

export default PluginUploadPage;
