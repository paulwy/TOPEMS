import { useTranslation } from 'react-i18next';
import CrudPage from '@/components/templates/CrudPage';
import { createCrudPageAdapter } from '@/schema-dsl/crudPageAdapter';
import { expenseLimitSchema } from '@/schemas/finance/expenseLimit';
import { expenseLimitApi } from '@/api/finance/expenseLimit';

const apiAdapter = createCrudPageAdapter(expenseLimitApi);

export default function FinanceExpenseLimitPage() {
  const { t } = useTranslation('finance');

  return (
    <CrudPage
      schema={expenseLimitSchema}
      apiAdapter={apiAdapter}
      breadcrumbs={[
        { label: t('finance.expense_limit.k27') },
        { label: t('finance.expense_limit.k0') },
      ]}
    />
  );
}
