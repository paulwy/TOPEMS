DROP SCHEMA IF EXISTS finance CASCADE;
DROP SCHEMA IF EXISTS archive CASCADE;
CREATE SCHEMA finance;

CREATE TABLE finance.core_finance_accounts (
    id            uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id     uuid,
    code          varchar(32) NOT NULL,
    name          varchar(128),
    parent_id     uuid,
    parent_code   varchar(32),
    level         integer,
    deleted_at    timestamptz,
    updated_at    timestamptz DEFAULT now()
);

INSERT INTO finance.core_finance_accounts (tenant_id, code, name, parent_id, level) VALUES
 ('11111111-1111-1111-1111-111111111111','1001','一级-误标4',NULL,4),
 ('11111111-1111-1111-1111-111111111111','1001001','二级-待挂父',NULL,7),
 ('11111111-1111-1111-1111-111111111111','1001001001','三级-待挂父',NULL,9),
 ('11111111-1111-1111-1111-111111111111','2002002','孤儿(无4位父)',NULL,5),
 ('11111111-1111-1111-1111-111111111111','2002002002','孤儿的孩子',NULL,9),
 ('11111111-1111-1111-1111-111111111111','3003','一级-已正确',NULL,1),
 ('11111111-1111-1111-1111-111111111111','3003003','二级-已挂父',NULL,2);
