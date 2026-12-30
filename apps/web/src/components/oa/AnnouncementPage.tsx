import React, { useState, useEffect, useMemo } from 'react';
import styles from './AnnouncementPage.module.css';
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';
import i18n from '@/i18n';
import { Plus, Search, RefreshCw, Calendar, User, Eye, Edit2, Trash2 } from 'lucide-react';

import {
  Badge,
  Button,
  Card,
  Drawer,
  FileUpload,
  Input,
  ListPageTemplate,
  Modal,
  Pagination,
  Select,
  Tabs,
  Tag,
  ToastContainer,
} from '@/components/ui';
import type { DataTableColumn, Toast, UploadFile } from '@/components/ui';
import { announcementApi } from '@/api/erp/core';
import type { CreateAnnouncementRequest } from '@/api/erp/core/announcement';
import { useAuthDisplayName } from '@/store/authStore';

import '@/theme/redesign-tokens.css';
import '@/theme/redesign-global.css';

const QUERY_KEY = ['oa', 'announcements'];

interface Announcement {
  id: string;
  title: string;
  content: string;
  author: string;
  created_at: string;
  category: string;
  status: string;
  priority: 'high' | 'normal' | 'low';
  views?: number;
}

const categoryConfig: Record<
  string,
  { label: string; variant: 'default' | 'info' | 'success' | 'warning' | 'error' }
> = {
  notice: { label: i18n.t('oa.announcement_page.k5'), variant: 'info' },
  announcement: { label: i18n.t('oa.announcement_page.k6'), variant: 'info' },
  policy: { label: i18n.t('oa.announcement_page.k7'), variant: 'success' },
  activity: { label: i18n.t('oa.announcement_page.k8'), variant: 'warning' },
  other: { label: i18n.t('oa.announcement_page.k9'), variant: 'default' },
};

const statusConfig: Record<
  string,
  { label: string; variant: 'success' | 'warning' | 'error' | 'info' | 'default' }
> = {
  published: { label: i18n.t('oa.announcement_page.k15'), variant: 'success' },
  draft: { label: i18n.t('oa.announcement_page.k16'), variant: 'warning' },
  archived: { label: i18n.t('oa.announcement_page.k17'), variant: 'default' },
};

const AnnouncementPage: React.FC = () => {
  const { t } = useTranslation();
  const queryClient = useQueryClient();
  // F-31：后端 CreateAnnouncementRequest.author 必填，此前前端不带该字段 → 422，
  // 表现就是“点保存没反应、公告列表不新增”。
  const displayName = useAuthDisplayName();

  const [activeTab, setActiveTab] = useState<'all' | 'published' | 'draft'>('all');
  const [searchQuery, setSearchQuery] = useState('');
  const [debouncedSearch, setDebouncedSearch] = useState('');
  const [categoryFilter, setCategoryFilter] = useState<string>('all');
  const [currentPage, setCurrentPage] = useState(1);
  const [pageSize, setPageSize] = useState(10);
  const [detailDrawerOpen, setDetailDrawerOpen] = useState(false);
  const [selectedAnnouncement, setSelectedAnnouncement] = useState<Announcement | null>(null);
  const [createModalOpen, setCreateModalOpen] = useState(false);
  const [deleteTarget, setDeleteTarget] = useState<Announcement | null>(null);
  const [toasts, setToasts] = useState<Toast[]>([]);

  // 新建公告表单
  const [formData, setFormData] = useState({
    title: '',
    content: '',
    category: 'notice',
    priority: 'normal' as 'high' | 'normal' | 'low',
  });
  const [attachments, setAttachments] = useState<UploadFile[]>([]);

  useEffect(() => {
    const timer = setTimeout(() => setDebouncedSearch(searchQuery.trim()), 300);
    return () => clearTimeout(timer);
  }, [searchQuery]);

  const pushToast = (type: Toast['variant'], message: string) => {
    const id = Date.now().toString();
    setToasts((prev) => [...prev, { id, variant: type, message }]);
    setTimeout(() => {
      setToasts((prev) => prev.filter((t) => t.id !== id));
    }, 4000);
  };

  const { data, isLoading, error, refetch } = useQuery({
    queryKey: [...QUERY_KEY, activeTab, debouncedSearch, categoryFilter],
    queryFn: async () => {
      const response = await announcementApi.list({ page: 1, pageSize: 50 });
      if (!response.success || !Array.isArray(response.data?.items)) {
        throw new Error(response.message || t('oa.announcement_page.error_load'));
      }
      return response.data.items.map((a) => ({
        id: a.id,
        title: a.title,
        content: a.content,
        author: a.author ?? '-',
        created_at: a.created_at,
        category: a.category ?? 'other',
        priority: (a.priority as 'high' | 'normal' | 'low' | undefined) ?? 'normal',
        status: a.status,
      }));
    },
  });

  const closeForm = () => {
    setCreateModalOpen(false);
    setSelectedAnnouncement(null);
    setFormData({ title: '', content: '', category: 'notice', priority: 'normal' });
  };

  const createMutation = useMutation({
    mutationFn: (data: CreateAnnouncementRequest) => announcementApi.create(data),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: QUERY_KEY });
      pushToast('success', t('oa.announcement_page.k45'));
      closeForm();
    },
    onError: (err) => {
      pushToast(
        'error',
        t('oa.announcement_page.toast.create_failed') +
          (err instanceof Error && err.message ? `: ${err.message}` : '')
      );
    },
  });

  const updateMutation = useMutation({
    mutationFn: ({ id, data }: { id: string; data: CreateAnnouncementRequest }) =>
      announcementApi.update(id, data),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: QUERY_KEY });
      pushToast('success', t('oa.announcement_page.k47'));
      closeForm();
    },
    onError: (err) => {
      pushToast(
        'error',
        t('oa.announcement_page.toast.update_failed') +
          (err instanceof Error && err.message ? `: ${err.message}` : '')
      );
    },
  });

  const deleteMutation = useMutation({
    mutationFn: (id: string) => announcementApi.delete(id),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: QUERY_KEY });
      pushToast('success', t('oa.announcement_page.k46'));
      setDeleteTarget(null);
    },
    onError: (err) => {
      pushToast(
        'error',
        t('oa.announcement_page.toast.delete_failed') +
          (err instanceof Error && err.message ? `: ${err.message}` : '')
      );
    },
  });

  const announcements = data ?? [];

  // 筛选
  const filteredAnnouncements = useMemo(() => {
    let result = announcements;
    if (activeTab !== 'all') {
      result = result.filter((a) => a.status === activeTab);
    }
    if (categoryFilter !== 'all') {
      result = result.filter((a) => a.category === categoryFilter);
    }
    if (debouncedSearch) {
      const query = debouncedSearch.toLowerCase();
      result = result.filter(
        (a) =>
          a.title.toLowerCase().includes(query) ||
          a.content.toLowerCase().includes(query) ||
          a.author.toLowerCase().includes(query)
      );
    }
    return result;
  }, [announcements, activeTab, categoryFilter, debouncedSearch]);

  // 分页数据计算
  const totalPages = Math.max(1, Math.ceil(filteredAnnouncements.length / pageSize));
  const pagedAnnouncements = filteredAnnouncements.slice(
    (currentPage - 1) * pageSize,
    currentPage * pageSize
  );

  // 筛选变化时重置页码
  useEffect(() => {
    setCurrentPage(1);
  }, [activeTab, categoryFilter, debouncedSearch]);

  const publishedCount = announcements.filter((a) => a.status === 'published').length;
  const draftCount = announcements.filter((a) => a.status === 'draft').length;

  const tabsConfig = [
    { id: 'all', label: t('oa.announcement_page.k14') },
    { id: 'published', label: t('oa.announcement_page.k15'), badge: publishedCount },
    { id: 'draft', label: t('oa.announcement_page.k16'), badge: draftCount },
  ];

  const formatTime = (value: string) => {
    try {
      const d = new Date(value);
      const pad = (n: number) => n.toString().padStart(2, '0');
      return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
    } catch {
      return value;
    }
  };

  const columns: DataTableColumn<Announcement>[] = [
    {
      key: 'title',
      header: t('oa.announcement_page.k21'),
      sortable: true,
      render: (row) => (
        <div>
          <div className={styles.il1}>
            {row.priority === 'high' && <Tag variant='error'>{t('oa.announcement_page.k18')}</Tag>}
            <span className={styles.il2}>{row.title}</span>
          </div>
          <div className={styles.il3}>
            <span className={styles.il4}>
              <User size={12} />
              {row.author}
            </span>
            <span className={styles.il5}>
              <Calendar size={12} />
              {formatTime(row.created_at)}
            </span>
            {row.views !== undefined && (
              <span className={styles.il6}>
                <Eye size={12} />
                {row.views}
              </span>
            )}
          </div>
        </div>
      ),
    },
    {
      key: 'category',
      header: t('oa.announcement_page.k22'),
      width: 100,
      render: (row) => {
        const config = categoryConfig[row.category] || categoryConfig.other;
        return <Badge variant={config.variant}>{config.label}</Badge>;
      },
    },
    {
      key: 'status',
      header: t('oa.announcement_page.k23'),
      width: 100,
      render: (row) => {
        const config = statusConfig[row.status] || statusConfig.draft;
        return <Badge variant={config.variant}>{config.label}</Badge>;
      },
    },
    {
      key: 'actions',
      header: t('oa.announcement_page.k24'),
      align: 'right',
      width: 150,
      render: (row) => (
        <div className={styles.il7}>
          <Button
            size='sm'
            variant='ghost'
            leftIcon={<Eye size={14} />}
            onClick={() => {
              setSelectedAnnouncement(row);
              setDetailDrawerOpen(true);
            }}
          >
            {t('oa.announcement_page.k25')}
          </Button>
          <Button
            size='sm'
            variant='ghost'
            leftIcon={<Edit2 size={14} />}
            onClick={() => {
              setSelectedAnnouncement(row);
              setFormData({
                title: row.title,
                content: row.content,
                category: row.category,
                priority: row.priority || 'normal',
              });
              setCreateModalOpen(true);
            }}
          >
            {t('oa.announcement_page.k26')}
          </Button>
          <Button
            size='sm'
            variant='ghost'
            leftIcon={<Trash2 size={14} />}
            onClick={() => setDeleteTarget(row)}
            className={styles.il8}
          >
            {t('oa.announcement_page.k27')}
          </Button>
        </div>
      ),
    },
  ];

  return (
    <>
      <ListPageTemplate<Announcement>
        header={{
          title: t('oa.announcement_page.k1'),
          subtitle: t('oa.announcement_page.k2'),
        }}
        toolbar={
          <>
            <div className={styles.il9}>
              <Input
                placeholder={t('oa.announcement_page.k3')}
                value={searchQuery}
                onChange={(e) => setSearchQuery(e.target.value)}
                leftIcon={<Search size={16} />}
                className={styles.il10}
              />
              <Select
                value={categoryFilter}
                onChange={(e) => setCategoryFilter(e.target.value)}
                options={[
                  { value: 'all', label: t('oa.announcement_page.k4') },
                  { value: 'notice', label: t('oa.announcement_page.k5') },
                  { value: 'announcement', label: t('oa.announcement_page.k6') },
                  { value: 'policy', label: t('oa.announcement_page.k7') },
                  { value: 'activity', label: t('oa.announcement_page.k8') },
                  { value: 'other', label: t('oa.announcement_page.k9') },
                ]}
                className={styles.il11}
              />
            </div>
            <div className={styles.il12}>
              <Button
                variant='ghost'
                leftIcon={<RefreshCw size={16} />}
                onClick={() => refetch()}
              >
                {t('oa.announcement_page.k10')}
              </Button>
              <Button
                variant='primary'
                leftIcon={<Plus size={16} />}
                onClick={() => {
                  setSelectedAnnouncement(null);
                  setFormData({ title: '', content: '', category: 'notice', priority: 'normal' });
                  setCreateModalOpen(true);
                }}
              >
                {t('oa.announcement_page.k11')}
              </Button>
            </div>
          </>
        }
        columns={columns}
        data={pagedAnnouncements}
        rowKey='id'
        loading={isLoading}
        error={error ? (error as Error).message : null}
        emptyTitle={t('oa.announcement_page.k12')}
        emptyDescription={t('oa.announcement_page.k13')}
        tableProps={{
          onRowClick: (row) => {
            setSelectedAnnouncement(row);
            setDetailDrawerOpen(true);
          },
        }}
      >
        <Tabs
          tabs={tabsConfig}
          activeTab={activeTab}
          onChange={(id) => setActiveTab(id as 'all' | 'published' | 'draft')}
        />
      </ListPageTemplate>

      {
        <div className={styles.il13}>
          <Pagination
            current={currentPage}
            total={totalPages}
            pageSize={pageSize}
            totalItems={filteredAnnouncements.length}
            onChange={setCurrentPage}
            showSizeChanger
            pageSizeOptions={[10, 20, 50]}
            onPageSizeChange={(size) => {
              setPageSize(size);
              setCurrentPage(1);
            }}
          />
        </div>
      }

      {/* 公告详情抽屉 */}
      <Drawer
        open={detailDrawerOpen}
        onClose={() => {
          setDetailDrawerOpen(false);
          setSelectedAnnouncement(null);
        }}
        title={t('oa.announcement_page.k28')}
        size='lg'
      >
        {selectedAnnouncement && (
          <div className={styles.il14}>
            {/* 标题区 */}
            <div>
              <div className={styles.il15}>
                {selectedAnnouncement.priority === 'high' && (
                  <Tag variant='error'>{t('oa.announcement_page.k18')}</Tag>
                )}
                <Badge
                  variant={categoryConfig[selectedAnnouncement.category]?.variant || 'default'}
                >
                  {categoryConfig[selectedAnnouncement.category]?.label ||
                    t('oa.announcement_page.k9')}
                </Badge>
                <Badge variant={statusConfig[selectedAnnouncement.status]?.variant || 'default'}>
                  {statusConfig[selectedAnnouncement.status]?.label ||
                    t('oa.announcement_page.k16')}
                </Badge>
              </div>
              <h2 className={styles.il16}>{selectedAnnouncement.title}</h2>
            </div>

            {/* 元信息 */}
            <div className={styles.il17}>
              <span className={styles.il18}>
                <User size={14} />
                {t('oa.announcement_page.k29', { author: selectedAnnouncement.author })}
              </span>
              <span className={styles.il19}>
                <Calendar size={14} />
                {t('oa.announcement_page.k30', {
                  time: formatTime(selectedAnnouncement.created_at),
                })}
              </span>
              {selectedAnnouncement.views !== undefined && (
                <span className={styles.il20}>
                  <Eye size={14} />
                  {t('oa.announcement_page.k31', { views: selectedAnnouncement.views })}
                </span>
              )}
            </div>

            {/* 正文 */}
            <Card title={t('oa.announcement_page.k32')}>
              <div className={styles.il21}>{selectedAnnouncement.content}</div>
            </Card>
          </div>
        )}
      </Drawer>

      {/* 发布/编辑公告弹窗 */}
      <Modal
        open={createModalOpen}
        onClose={closeForm}
        title={
          selectedAnnouncement && formData.title
            ? t('oa.announcement_page.k33')
            : t('oa.announcement_page.k34')
        }
        size='lg'
        footer={
          <>
            <Button
              variant='ghost'
              onClick={closeForm}
            >
              {t('oa.announcement_page.k35')}
            </Button>
            <Button
              variant='primary'
              onClick={() => {
                // 后端 CreateAnnouncementRequest.author 必填，但「当前登录人」缺失时
                // 不能拿 'system' 之类的常量顶上——那会把一条伪造的操作人写进公告记录。
                // 这里明确拒绝并提示，让用户重新登录，而不是安静地伪造身份。
                if (!displayName) {
                  pushToast('error', i18n.t('oa.announcement_page.author_unavailable'));
                  return;
                }
                const payload: CreateAnnouncementRequest = {
                  title: formData.title.trim(),
                  content: formData.content.trim(),
                  category: formData.category,
                  priority: formData.priority,
                  author: displayName,
                };
                if (selectedAnnouncement) {
                  updateMutation.mutate({ id: selectedAnnouncement.id, data: payload });
                } else {
                  createMutation.mutate(payload);
                }
              }}
              disabled={!formData.title.trim() || !formData.content.trim()}
              loading={createMutation.isPending || updateMutation.isPending}
            >
              {selectedAnnouncement && formData.title
                ? t('oa.announcement_page.k36')
                : t('oa.announcement_page.k34')}
            </Button>
          </>
        }
      >
        <div className={styles.il22}>
          <div>
            <label
              htmlFor='announcement-title'
              className={styles.il23}
            >
              {t('oa.announcement_page.k37')}
            </label>
            <Input
              id='announcement-title'
              value={formData.title}
              onChange={(e) => setFormData({ ...formData, title: e.target.value })}
              placeholder={t('oa.announcement_page.k38')}
              required
            />
          </div>

          <div className={styles.il24}>
            <div>
              <label
                htmlFor='announcement-category'
                className={styles.il25}
              >
                {t('oa.announcement_page.k39')}
              </label>
              <Select
                id='announcement-category'
                value={formData.category}
                onChange={(e) => setFormData({ ...formData, category: e.target.value })}
                options={[
                  { value: 'notice', label: t('oa.announcement_page.k5') },
                  { value: 'announcement', label: t('oa.announcement_page.k6') },
                  { value: 'policy', label: t('oa.announcement_page.k7') },
                  { value: 'activity', label: t('oa.announcement_page.k8') },
                  { value: 'other', label: t('oa.announcement_page.k9') },
                ]}
              />
            </div>
            <div>
              <label
                htmlFor='announcement-priority'
                className={styles.il26}
              >
                {t('oa.announcement_page.k40')}
              </label>
              <Select
                id='announcement-priority'
                value={formData.priority}
                onChange={(e) =>
                  setFormData({
                    ...formData,
                    priority: e.target.value as 'high' | 'normal' | 'low',
                  })
                }
                options={[
                  { value: 'high', label: t('oa.announcement_page.k18') },
                  { value: 'normal', label: t('oa.announcement_page.k19') },
                  { value: 'low', label: t('oa.announcement_page.k20') },
                ]}
              />
            </div>
          </div>

          <div>
            <label
              htmlFor='announcement-content'
              className={styles.il27}
            >
              {t('oa.announcement_page.k41')}
            </label>
            <textarea
              id='announcement-content'
              value={formData.content}
              onChange={(e) => setFormData({ ...formData, content: e.target.value })}
              placeholder={t('oa.announcement_page.k42')}
              rows={10}
              className={styles.il28}
            />
          </div>

          <div>
            <label
              htmlFor='announcement-attachments'
              className={styles.il29}
            >
              {t('oa.announcement_page.k43')}
            </label>
            <FileUpload
              id='announcement-attachments'
              value={attachments}
              onChange={setAttachments}
              multiple
              maxSize={10}
              accept='.pdf,.doc,.docx,.xls,.xlsx,.ppt,.pptx,.txt,.zip,.rar,.jpg,.jpeg,.png'
              hint={t('oa.announcement_page.k44')}
            />
          </div>
        </div>
      </Modal>

      <Modal
        open={deleteTarget !== null}
        onClose={() => setDeleteTarget(null)}
        title={t('oa.announcement_page.k48')}
        size='sm'
        footer={
          <>
            <Button
              variant='ghost'
              onClick={() => setDeleteTarget(null)}
            >
              {t('oa.announcement_page.k35')}
            </Button>
            <Button
              variant='danger'
              loading={deleteMutation.isPending}
              onClick={() => {
                if (deleteTarget) deleteMutation.mutate(deleteTarget.id);
              }}
            >
              {t('oa.announcement_page.k27')}
            </Button>
          </>
        }
      >
        <p>{t('oa.announcement_page.k49')}</p>
      </Modal>

      <ToastContainer
        toasts={toasts}
        onDismiss={(id) => setToasts((prev) => prev.filter((t) => t.id !== id))}
      />
    </>
  );
};

export default AnnouncementPage;
