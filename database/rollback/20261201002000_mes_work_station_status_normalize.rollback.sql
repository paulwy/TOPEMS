-- 回滚：仅移除取值约束；状态归一映射不可逆（running/idle 仍可直接写入数据列）
ALTER TABLE IF EXISTS mes.work_stations
    DROP CONSTRAINT IF EXISTS chk_work_stations_status;
