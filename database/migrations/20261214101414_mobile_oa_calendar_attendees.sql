-- mobile_oa_calendar_attendees：新建 mobile 日程参会人表，闭合 /schedule/events/{id}/attendees 与 /schedule/events/attending
--
-- 背景：svc/mobile 日程接口一直有「添加/移除参会人」与「我参与的事件」，但没有对应表，
-- 端点只能返回 200 占位（无落库）或空列表（见 PR #1742 的「不在本 PR」段落）。
-- 幂等：靠 IF NOT EXISTS / DROP ... IF EXISTS 判重，可安全重放。

CREATE TABLE IF NOT EXISTS mobile.oa_calendar_attendees (
    id         uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id  uuid NOT NULL,
    event_id   uuid NOT NULL REFERENCES mobile.oa_calendar_events(id) ON DELETE CASCADE,
    user_id    uuid NOT NULL,
    role       text NOT NULL DEFAULT 'guest',
    response   text NOT NULL DEFAULT 'pending',
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT oa_calendar_attendees_event_user_key UNIQUE (event_id, user_id)
);

CREATE INDEX IF NOT EXISTS idx_oa_calendar_attendees_user
    ON mobile.oa_calendar_attendees (tenant_id, user_id);

ALTER TABLE mobile.oa_calendar_attendees ENABLE ROW LEVEL SECURITY;
ALTER TABLE mobile.oa_calendar_attendees FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS rls_tenant_isolation ON mobile.oa_calendar_attendees;
CREATE POLICY rls_tenant_isolation ON mobile.oa_calendar_attendees
    FOR ALL
    USING (current_setting('app.tenant_id', true) IS NULL
           OR current_setting('app.tenant_id', true) = ''
           OR tenant_id IS NULL
           OR tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (current_setting('app.tenant_id', true) IS NULL
           OR current_setting('app.tenant_id', true) = ''
           OR tenant_id IS NULL
           OR tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);

COMMENT ON TABLE mobile.oa_calendar_attendees IS '日程参会人（/schedule/events/{id}/attendees 与 /schedule/events/attending 的落库表）';
COMMENT ON COLUMN mobile.oa_calendar_attendees.response IS '参与状态：pending / accepted / declined / tentative';

-- 事件本体补两列：status（PUT /schedule/events/{id}/status 此前只碰 updated_at，属假成功）
-- 与 organizer_id（「我的日程」此前不区分用户，返回全租户事件）。
ALTER TABLE mobile.oa_calendar_events ADD COLUMN IF NOT EXISTS status text NOT NULL DEFAULT 'confirmed';
ALTER TABLE mobile.oa_calendar_events ADD COLUMN IF NOT EXISTS organizer_id uuid;

DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint
         WHERE conname = 'ck_oa_calendar_events_status_sc'
           AND conrelid = 'mobile.oa_calendar_events'::regclass
    ) THEN
        ALTER TABLE mobile.oa_calendar_events
            ADD CONSTRAINT ck_oa_calendar_events_status_sc
            CHECK (status IN ('confirmed', 'tentative', 'cancelled'));
    END IF;
END $$;

CREATE INDEX IF NOT EXISTS idx_oa_calendar_events_organizer
    ON mobile.oa_calendar_events (tenant_id, organizer_id);

COMMENT ON COLUMN mobile.oa_calendar_events.status IS '日程状态：confirmed / tentative / cancelled';
COMMENT ON COLUMN mobile.oa_calendar_events.organizer_id IS '创建人（organizer）；为空表示历史数据未回填，仅按参会人身份参与查询';