import React, { useEffect } from 'react';
import TablePagination from '@mui/material/TablePagination';
import type { TablePaginationProps } from '@mui/material/TablePagination';

/**
 * 带页码收敛的 MUI TablePagination。
 *
 * MUI 原生组件在删除末页数据后允许 page 越界，只会在控制台告警并展示空页。
 * 这里在不改变原有 props 契约的前提下，把越界页码自动拉回最后一页。
 */
export const ClampedTablePagination: React.FC<TablePaginationProps> = (props) => {
  const { page = 0, count = 0, rowsPerPage = 10, onPageChange } = props;
  const lastPage =
    count > 0 && rowsPerPage > 0 ? Math.max(0, Math.ceil(count / rowsPerPage) - 1) : 0;

  useEffect(() => {
    if (count <= 0 || rowsPerPage <= 0) return;
    if (page > lastPage) {
      onPageChange?.(null, lastPage);
    }
  }, [count, lastPage, onPageChange, page, rowsPerPage]);

  return (
    <TablePagination
      {...props}
      showFirstButton={props.showFirstButton ?? true}
      showLastButton={props.showLastButton ?? true}
      // 收敛完成前先按最后一页展示，避免 MUI 输出 page prop out of range 告警
      page={count > 0 ? Math.min(page, lastPage) : page}
    />
  );
};

export default ClampedTablePagination;
