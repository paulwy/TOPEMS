-- B2/B3（2026-11-30）：处置跨 schema 的影子副本表。
--
-- 背景：仓库历史上出现过"同一个表在多个 schema 各有一份"的错位——
--   · 权威表在业务 schema（ehs.qa_ehs_hazards），public / qms 下各留一份空副本；
--   · 菜单权威在 public.core_menus，flow 下又有一份空副本（20261027200000 删过一次，
--     20261007000009_align_orphan_tables_selfheal3 又从建库脚本里建回来）。
-- 空副本的危害不是占空间，而是 search_path 一旦排序不对，读写会落到副本上，
-- 看起来"成功"其实写进了没有人读的表。
--
-- 做法（保守）：先改名不删，观察一周确认无查询再来第二轮删。
-- 每张表都断言 0 行——非 0 直接 RAISE EXCEPTION 拒绝执行，避免误伤真实数据。

DO $$
DECLARE
    moved text[] := '{}';
    n bigint;
BEGIN
    -- 1) public.qa_ehs_hazards（权威在 ehs.qa_ehs_hazards）
    IF to_regclass('public.qa_ehs_hazards') IS NOT NULL THEN
        EXECUTE 'SELECT count(*) FROM public.qa_ehs_hazards' INTO n;
        IF n > 0 THEN
            RAISE EXCEPTION 'public.qa_ehs_hazards 有 % 行，不是空副本，拒绝改名（需人工判读来源）', n;
        END IF;
        EXECUTE 'ALTER TABLE public.qa_ehs_hazards RENAME TO _deprecated_qa_ehs_hazards_20261130';
        moved := array_append(moved, 'public.qa_ehs_hazards');
    END IF;

    -- 2) qms.qa_ehs_hazards（integration 注释已明确"原直写 qms 为错写表"）
    IF to_regclass('qms.qa_ehs_hazards') IS NOT NULL THEN
        EXECUTE 'SELECT count(*) FROM qms.qa_ehs_hazards' INTO n;
        IF n > 0 THEN
            RAISE EXCEPTION 'qms.qa_ehs_hazards 有 % 行，不是空副本，拒绝改名', n;
        END IF;
        EXECUTE 'ALTER TABLE qms.qa_ehs_hazards RENAME TO _deprecated_qa_ehs_hazards_20261130';
        moved := array_append(moved, 'qms.qa_ehs_hazards');
    END IF;

    -- 3) flow.core_menus / flow.core_menu_groups（权威在 public）
    IF to_regclass('flow.core_menus') IS NOT NULL THEN
        EXECUTE 'SELECT count(*) FROM flow.core_menus' INTO n;
        IF n > 0 THEN
            RAISE EXCEPTION 'flow.core_menus 有 % 行，不是空副本，拒绝改名', n;
        END IF;
        EXECUTE 'ALTER TABLE flow.core_menus RENAME TO _deprecated_core_menus';
        moved := array_append(moved, 'flow.core_menus');
    END IF;

    IF to_regclass('flow.core_menu_groups') IS NOT NULL THEN
        EXECUTE 'SELECT count(*) FROM flow.core_menu_groups' INTO n;
        IF n > 0 THEN
            RAISE EXCEPTION 'flow.core_menu_groups 有 % 行，不是空副本，拒绝改名', n;
        END IF;
        EXECUTE 'ALTER TABLE flow.core_menu_groups RENAME TO _deprecated_core_menu_groups';
        moved := array_append(moved, 'flow.core_menu_groups');
    END IF;

    RAISE NOTICE '影子副本已改名（观察期一周，无查询后再 DROP）：%', array_to_string(moved, ', ');
END $$;
