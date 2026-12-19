-- 回滚：把 105 条账本 checksum 写回 2026-12-19 回填前的 CRLF 口径值
-- 由 docs/audit/2026-12/migration-checksum-口径统一-2026-12-19.md 生成；执行前请确认 .env / --dsn 指向目标库
\set ON_ERROR_STOP on
begin;

-- 20261118110000_platform_corpus_rls_strict.sql
update public._sqlx_migrations set checksum = decode('baadd922ee288949887f370a462f754028983e143f41135bc28fc16ded8d31d1e96c0e8bd9f0a6f06751c70b22143143','hex') where version = 20261118110000;
-- 20261118111000_system_only_sessions_rls_finalize.sql
update public._sqlx_migrations set checksum = decode('40c3b95e717414b0b5e779f29cddde3f913ed968711ba8692ce7a2f1bd41f6e210b7e03c88fdb339a08f9c5b81df1be6','hex') where version = 20261118111000;
-- 20261118160000_flow_shadow_copies_rename_deprecated.sql
update public._sqlx_migrations set checksum = decode('9b6a02933bc14702309ff01aba419aaea078a99b29ab4dab62458e35220077d6248bbeda62e2cd5d1c0bcc5929599849','hex') where version = 20261118160000;
-- 20261119000001_iam_permission_identity_guard.sql
update public._sqlx_migrations set checksum = decode('742bb040fe5e331cf308e319c8fa6afa3a1f6112930f2432aa811375eb99e511375d7da66106de2f0d1a4879aed0ec23','hex') where version = 20261119000001;
-- 20261119110000_drop_dead_tables_batch2.sql
update public._sqlx_migrations set checksum = decode('6409219de5cfbebc801ae965848902aeb9fcf29fb0d6914dd051c35de639185745bca5f745d6e3cdc81256091efb5ff3','hex') where version = 20261119110000;
-- 20261119130000_rls_normalize_batch1_drop_duplicate_legacy.sql
update public._sqlx_migrations set checksum = decode('0713d243ca1597f18d8c105032d17dcbe71fd35ac9da1da704a5b74c06bbbb393367b5b192d74a977726175f95028a0a','hex') where version = 20261119130000;
-- 20261119131000_rls_normalize_batch2_rename_legacy.sql
update public._sqlx_migrations set checksum = decode('293c2efa8ddefe05d65d2fb3a86ba965d4de36bc1ec75c232591f62fe881284a25e75a4263b52036a87df1da5a42721d','hex') where version = 20261119131000;
-- 20261119141000_rls_intentional_policies_guard.sql
update public._sqlx_migrations set checksum = decode('956853164c98d6870b957c82e4f606dfa3e8d5dac77746be156606c83f1656c1655636cbd94f066a7d5cea5b8b72617e','hex') where version = 20261119141000;
-- 20261119170000_seed_core_plugin_categories.sql
update public._sqlx_migrations set checksum = decode('fe3d0912e72fd6adfc14dd0692eb2032b7a31f4762a026cff82e0fefc9ab10db43473daca6d236ddfc707eacd84fb60b','hex') where version = 20261119170000;
-- 20261119210000_rls_normalize_erp_consolidation_policy_rename.sql
update public._sqlx_migrations set checksum = decode('56227726b82570ad5996f092d5939de444306172c30e636ee0af2f232c04bf9923d33e2c4f5141796ca34363a84a21bd','hex') where version = 20261119210000;
-- 20261119220000_iam_resource_acl_read_permission.sql
update public._sqlx_migrations set checksum = decode('ef23260a1fa042a0ce5c5255afbb0f4eb53cdb412ee9d6ad5da05f3f63d4a9cf9f02941c0db49676eccd703cf904991e','hex') where version = 20261119220000;
-- 20261119230000_rls_dedupe_finance_u8_import_records_policy.sql
update public._sqlx_migrations set checksum = decode('f14ecb40433073b62d858ab36793e9c07572b1f848ae8c72d154d73ca02e73965eb148eea0a55954eac4786ae7798804','hex') where version = 20261119230000;
-- 20261119233000_iam_legacy_permission_convergence.sql
update public._sqlx_migrations set checksum = decode('d483893c5fe222af4b1d2db7bf611f245a75acdec4dd9f1e130b2c446be9ccf747b30abb16477f2e0206192abacad87e','hex') where version = 20261119233000;
-- 20261120090000_mes_column_typmod_align.sql
update public._sqlx_migrations set checksum = decode('260e6896d696d5e0af364899395da3f04accf6d25e2ea732bbcc065f0e485c0922ad32870dde438e1d71fb8c0c75b28b','hex') where version = 20261120090000;
-- 20261120100000_menu_crm_permission_alias_fix.sql
update public._sqlx_migrations set checksum = decode('faa756bf2a92af7b26c3c9ec15581166c9e165dc6e63f9197f9c44f4552e8bcfe195e6642f147e88800b39573816edd6','hex') where version = 20261120100000;
-- 20261120120000_ai_drop_duplicate_chunk_document_idx.sql
update public._sqlx_migrations set checksum = decode('cbb6c6b22cc597063d3c9785025658a61e8f9a8cdb6f6b2bbd8ae51afebf55797657c3832d5d19cc52e01f1d069c34da','hex') where version = 20261120120000;
-- 20261120180000_portal_schema_canonical.sql
update public._sqlx_migrations set checksum = decode('0e75415c4a341e05bd314db08ba13e62058ed15bb1f8905fe90b54c12cca1010363675c65ca17cbcf58bef0bea75406d','hex') where version = 20261120180000;
-- 20261120200000_lims_schema_canonical.sql
update public._sqlx_migrations set checksum = decode('318f76bc4531be4ef7b2c963eb2433aab28cca31bb307124f5d904e483192eb66afdc03c1488266cb2f742956f7f4c34','hex') where version = 20261120200000;
-- 20261120220000_wms_drop_resurrected_dead_tables.sql
update public._sqlx_migrations set checksum = decode('1cf7b9c572ddd51f3220d56c6f93d176d65a85c9a5afece5bd96ebdc2d7e0a6de6bcbb613f018da3500f737541d6b6cb','hex') where version = 20261120220000;
-- 20261120235930_hrm_drop_resurrected_dead_tables.sql
update public._sqlx_migrations set checksum = decode('184e0e015a469a45745d652b765aa566f3a8cd38475c78c1b5a0eb4b08c92d7f1c39bf513ca1d2a86473eb01c35e1b44','hex') where version = 20261120235930;
-- 20261121100000_erp_schema_canonical.sql
update public._sqlx_migrations set checksum = decode('5de16318bee1047be357741c1b30e4796f3a60172f1dc8a1f4716ed337bf0c0890be76405ebf085cad56cdfc9c4ef490','hex') where version = 20261121100000;
-- 20261121220000_finance_opening_balances_move.sql
update public._sqlx_migrations set checksum = decode('762dea411945b91f3588381369608fc6f09f3fa6aa00e4f93a94a9da19d60f4e79aab4ffd6a6fb63a5fd8defb082a312','hex') where version = 20261121220000;
-- 20261122100000_mes_production_orders_quantity_finalize_bigint.sql
update public._sqlx_migrations set checksum = decode('70a6a906d0635044a3ebbd48fe9f8e05e05db37842b1103a50337604b3ce8bd68f8959ae240bd620ba0f8d10da554986','hex') where version = 20261122100000;
-- 20261123110000_monitor_settings_company_scope.sql
update public._sqlx_migrations set checksum = decode('5693244aa1c52bb6846eb60409e97cce446514f7d356b8cf09747abff89da123c95a5f233cec8abe4ce481466d79350e','hex') where version = 20261123110000;
-- 20261123120000_system_settings_company_scope.sql
update public._sqlx_migrations set checksum = decode('18fd6b5e410d951fe1f0705e7186159bb969650413c5125839660255573d00b160d4c4be02852d60bd6ed6288eaa7f70','hex') where version = 20261123120000;
-- 20261123140000_erp_sales_orders_company_id.sql
update public._sqlx_migrations set checksum = decode('8624006b8061d0f1bf4b6569696094440390ff45533a2a2786328e70de5c5a7ccf487c1a882b506b07c9a72d22bd6415','hex') where version = 20261123140000;
-- 20261123141000_erp_purchase_orders_company_id.sql
update public._sqlx_migrations set checksum = decode('d5cc37ba4b77c473cbf385562af0aa0b49d716efb1a4657a4fef12ee4983c8b13a096c5ef9d19a21cdf9cc3ed45136ea','hex') where version = 20261123141000;
-- 20261124110000_finance_expenses_status_default.sql
update public._sqlx_migrations set checksum = decode('d4aad8efb17cd137433b039c221f09c0fd0adb9a26d947aabfcc040912904ecd587d0a0ee368140cc33865a58674aa85','hex') where version = 20261124110000;
-- 20261124190000_public_mdm_reconciliation_timestamptz.sql
update public._sqlx_migrations set checksum = decode('7d43c714e6d6509d56be7a9a0bc426fd6c0ebbb937b14873ac51e6f08d2deeb88a554eea7e6f6815f909f4518f0a2622','hex') where version = 20261124190000;
-- 20261125003000_mobile_oa_tenant_id_uuid.sql
update public._sqlx_migrations set checksum = decode('bb43eebc6a3a2c4117d0b1344663145e1afd1038e02a4794c365a41bd25c6e99adb45a096c635ccb84e8ca345542c13b','hex') where version = 20261125003000;
-- 20261125011000_mes_material_requirement_status_standard.sql
update public._sqlx_migrations set checksum = decode('c4a1aaf4598c997fd2e2fd7742d98483c8138b08ee780062f4c321305bf46f619e651e67b21577a653d2fd8002db6779','hex') where version = 20261125011000;
-- 20261126110000_drop_legacy_core_users.sql
update public._sqlx_migrations set checksum = decode('eace9692b7b643c3b10eec1afb57214004a2e00f9c850b366dea418792fa10526dac083ccfbbdc6f6db22fa977100e89','hex') where version = 20261126110000;
-- 20261126130000_search_projection_public_rows.sql
update public._sqlx_migrations set checksum = decode('a318599a601147634181a0c58da03eee2f3728756cd2b7193a0be40714ec52870e825772b4f1fa0c84214906bb9a2808','hex') where version = 20261126130000;
-- 20261126160000_erp_public_rows_read_visibility.sql
update public._sqlx_migrations set checksum = decode('685986e960021c8de6fa748db96c9438893de39e4973caa04fbbb8be1af7677a22ce54d215773a9b2a2dc74254c48ba8','hex') where version = 20261126160000;
-- 20261126160001_iam_tenant_permissions_rls_fail_closed.sql
update public._sqlx_migrations set checksum = decode('efdee3ba3063f6a223c8a872207cc8f853a33dc8d77a2c12299706f33ce55fcdb220f0bf508f31de9255a289714c74c1','hex') where version = 20261126160001;
-- 20261126170000_drop_iam_users_legacy_columns.sql
update public._sqlx_migrations set checksum = decode('18fa2da5e8f4edb7dc2b038ab77969377e311e245923c9f88401b938be314ca8b313a4b3c4f7e8262eb21c598fee9304','hex') where version = 20261126170000;
-- 20261126180000_dedupe_core_role_permissions.sql
update public._sqlx_migrations set checksum = decode('87d15dd16d10ee42d4037aa3ae691e4968d6a52722b114e84aa10ffbb81b6a5364c1cc59910da3033c4125bdca64dc9f','hex') where version = 20261126180000;
-- 20261126190000_mes_basics_tenant_not_null.sql
update public._sqlx_migrations set checksum = decode('68fa1ba32eb7aa50885e0da07ff7fa3b2595fff5df36819c26dcd79dc02438e99fb70c192f9426cdad989d13cb63ab4f','hex') where version = 20261126190000;
-- 20261127120000_mes_basics_code_unique_tenant_scope.sql
update public._sqlx_migrations set checksum = decode('05faa70c2ed89384943688706139e64937846e783623c2bd39594357fdb365131f2e1b7750b3fc4f485b323597031819','hex') where version = 20261127120000;
-- 20261127190000_mes_tenant_id_not_null.sql
update public._sqlx_migrations set checksum = decode('a2f7cd37aae31c93cac51ab5034f5b7c46556df374c44fab9481cd58fe80dc7572e93d32b3dde5cd35fbe3d231620a02','hex') where version = 20261127190000;
-- 20261127200000_drop_dead_public_storage_cluster.sql
update public._sqlx_migrations set checksum = decode('93dc5a2da0c8410633a0b1ef0f7e3800db10382e455a51c7865ae286f9b755e1e3741c95cdcae90e8f24f8fccc570fb0','hex') where version = 20261127200000;
-- 20261127220000_flow_doc_service_shadow_cleanup.sql
update public._sqlx_migrations set checksum = decode('a99ca0054bc52753643bf31eb5112e714e59c6fd0dafd0776946bc0bd917219ccd93cd2f35a8395c28e510e419acfcee','hex') where version = 20261127220000;
-- 20261127252000_supplier_credit_rating_backfill.sql
update public._sqlx_migrations set checksum = decode('46abb3bede0554cb60c3a3229a09603a9fd6b7ec50f8caf978d38a33b4b6b26385aaa1632b58b80f729e2d19a53451f2','hex') where version = 20261127252000;
-- 20261128130000_mobile_app_settings.sql
update public._sqlx_migrations set checksum = decode('394ada7882d53c379a7b13c4183aeb942c47b86293cb6ffae0e3d882f787a15f788f85c96b43c8e02efb41b9ee9d7287','hex') where version = 20261128130000;
-- 20261128140000_wms_picking_policy.sql
update public._sqlx_migrations set checksum = decode('7cfe9d3926ce2e70470ca1327f669e0c6faec88fca123170b9dd69ae34b310a7b83f25a941adb60a17cf69ef2d47e357','hex') where version = 20261128140000;
-- 20261129120000_mobile_status_constraint_drift.sql
update public._sqlx_migrations set checksum = decode('39c390fd5893bd17d7dc38221edc173450f08ca9e8ed54496268927d21545549470aaaa5ba19f6d3dfa6d7591399bba4','hex') where version = 20261129120000;
-- 20261129140000_scm_comparison_inquiry_optional.sql
update public._sqlx_migrations set checksum = decode('b1f9dd43de853ff61734c3abdf9bf79e1889e0d6162f3ea71f0f76a7763b206aba47ce6c801f14d473ecb5381a050d19','hex') where version = 20261129140000;
-- 20261129190000_menu_seed_ehs_dict.sql
update public._sqlx_migrations set checksum = decode('881a854cc73cb7f441fe6f20892109b58596a9080fab520415bf031338ca3665caabb39f01a17652fa9f9c28a6b4e860','hex') where version = 20261129190000;
-- 20261129200000_scm_inquiry_award.sql
update public._sqlx_migrations set checksum = decode('469356cf0fd1c6047a6c66dfe4c919c610d1cea73f44c107d110560e811858f3ade42d20a7c6518a0d3b22489f4f2c7f','hex') where version = 20261129200000;
-- 20261129240000_scm_purchase_contract_supplier_name.sql
update public._sqlx_migrations set checksum = decode('606c28708c07571f30e6140c0a381839fc7a2aa96048b6383ecff3443f0d6a4594f7dcacb0bc066e2bafb200ebc1fd4c','hex') where version = 20261129240000;
-- 20261129260000_finance_audit_risk_write_permissions.sql
update public._sqlx_migrations set checksum = decode('c24028356e26deb86c9370ab7967d8a31147eca32799a99388a114cd34b49b594122e6a7e843da81d63811af58263f79','hex') where version = 20261129260000;
-- 20261130000001_seed_scm_supplier_products_menu.sql
update public._sqlx_migrations set checksum = decode('1fe82d98e62882d9e25df556c0d50db24bf82bfed925d2a64e24c849801ade4f0120e80c85a1651a6a7928bad76fbe5a','hex') where version = 20261130000001;
-- 20261201000000_rls_catalog_write_guard_and_null_backfill.sql
update public._sqlx_migrations set checksum = decode('5ced5dbf3dd0f82d6f85fe5fbd99db2577d31cdb5b648e7c7f7dbd490f13bfdaa989802bfe048ddf6c88f7c9b47c3739','hex') where version = 20261201000000;
-- 20261201003000_master_data_uoms_seed.sql
update public._sqlx_migrations set checksum = decode('fbff619c8eebae2749e524c121706293397716f0b082489df527048e00babc2d5454e365101ad6436bc8e5a72161f7a2','hex') where version = 20261201003000;
-- 20261201010000_mobile_write_permission_split.sql
update public._sqlx_migrations set checksum = decode('97747eb136d687e90ddf7769bee5bd9eadd97f8bfc8a9d835009460cd64e2fefd371853a499b644d860ea896eedb15e0','hex') where version = 20261201010000;
-- 20261201030000_rs_audit_logs_ip_address_text.sql
update public._sqlx_migrations set checksum = decode('f35c8f1621944a6f9f2ad49b1dccf3ba4bff4fd411f3a4c19b5ed48579e8e38b833283d8e6dd2ca696edb6d33cd1f20c','hex') where version = 20261201030000;
-- 20261201040000_scm_contract_execution_demo.sql
update public._sqlx_migrations set checksum = decode('8153b84ddc12c23716aa8e9e3496d8617a56c44201655844f9961bb0618a4ed107f0cd4050157d5606132ddc3a168395','hex') where version = 20261201040000;
-- 20261201050000_scm_po_inbound_demo.sql
update public._sqlx_migrations set checksum = decode('fb5bb0562d607078998f5a8434e5b70637a27c77954efd26cfde363d48ff2456d8a28efc25342db6a530b3ca3ab71405','hex') where version = 20261201050000;
-- 20261201060000_scm_inbound_receipt_demo.sql
update public._sqlx_migrations set checksum = decode('cea8282b59cf273f22165d62a50a18536decf2f25df5ec5297eb75dd25b3e3579e3b003462cc86889dc499bb3f7ae13c','hex') where version = 20261201060000;
-- 20261202000000_menu_seed_frontend_gap_fix.sql
update public._sqlx_migrations set checksum = decode('630dfd761c97ec4a0c97cb80aafee3ce1926d01e8be9714ffc0a68ddf5005b24edb21fb4df479c06f3adb1cf784f2a89','hex') where version = 20261202000000;
-- 20261202000004_finance_accounting_subject_read_permission.sql
update public._sqlx_migrations set checksum = decode('f5737a24099eefa4656f7b0191d191b89e1d749225bf53e050ffba43d03986a07a600b99a170fac37b0b6eefdae7bc73','hex') where version = 20261202000004;
-- 20261202000005_normalize_master_plugin_codes.sql
update public._sqlx_migrations set checksum = decode('4aead942f7804893a17b1b9ea68d0c9a8ac4920d8cab32fd56fe8bfa9b0b0eadfeb847985f4aa32d452ff075b7290272','hex') where version = 20261202000005;
-- 20261202000006_dispose_shadow_copies.sql
update public._sqlx_migrations set checksum = decode('60e5a4974dab7d5b53c093a80cdb4a178f2b65fedbde1b3bf35fc3a9cb85d42a587234a1c5dd4f596a4bf77a87c4474b','hex') where version = 20261202000006;
-- 20261202000007_status_check_batch1.sql
update public._sqlx_migrations set checksum = decode('e2d9ddd30ee7e269f00888fbe609c7d445f53ca199ec786170fc14ff8e16539b236ea8f4b64569b99e7d60986464bab5','hex') where version = 20261202000007;
-- 20261202000009_revert_borrowed_status_checks.sql
update public._sqlx_migrations set checksum = decode('c5a0f6174517d82095db7faeefae8d88fbcc4ca9846b9fd89d2507cdb6f840a82b2aa8f14b2eeb9fd4fc817abbd0af5e','hex') where version = 20261202000009;
-- 20261202000012_rls_tenant_isolation_uncovered.sql
update public._sqlx_migrations set checksum = decode('3a1e8abdc7455115e4ad91aacee376550673d6afeda5d10c5147a2ddf64437b2ed17d8f4db832058b99a94ca91c550bc','hex') where version = 20261202000012;
-- 20261202000013_drop_duplicate_policy_core_migration_history.sql
update public._sqlx_migrations set checksum = decode('caaace67a37fee7f19b75d8c7aac9f5cc752c84378a798abb7628fe8a7b9315d49cbc349692b357acbb3a39b07da7ea2','hex') where version = 20261202000013;
-- 20261202000014_archive_lims_audit_logs_shell.sql
update public._sqlx_migrations set checksum = decode('046b39f9b4202de3ca77b5942456b2541fd964081bb0e97be527031d7abdd7a4a72f8dc6772edf8fa7fb00fcdd76cc66','hex') where version = 20261202000014;
-- 20261202000023_archive_lims_legacy_and_empty_plugin_schemas.sql
update public._sqlx_migrations set checksum = decode('bad645ea75203bb905d134d074db248c50d8fc9f88187dbb81ea51d8496f390eea1726dbaba3a981acbdb60b79363e09','hex') where version = 20261202000023;
-- 20261202000025_archive_unimplemented_portal_tables.sql
update public._sqlx_migrations set checksum = decode('f3de0cb20796ae3d23c6a6117b6912217ea991c453ccfec865a4b849429afea774a127555aac1df6fcc462b03bf773ec','hex') where version = 20261202000025;
-- 20261202000027_insert_im_chat_menu.sql
update public._sqlx_migrations set checksum = decode('4f7e8a100463eaedfec7d42b0f3a6013f49abf57f3c35a342f871ac1856fa8ddf14d2270b47f2003f603fda985c2c947','hex') where version = 20261202000027;
-- 20261202000031_scm_inventory_ledger_menu.sql
update public._sqlx_migrations set checksum = decode('f48f7046121b6820953420f28e1299fecb072ee5a723061b3b71cfe4d839d48fcbff3428ed12b6e8ecc99933dd4634e4','hex') where version = 20261202000031;
-- 20261202000032_scm_delivery_receipt_demo.sql
update public._sqlx_migrations set checksum = decode('ac6110183852d66b5bcef0664aeb11dfd716cf4d3cb5d67778ed9d3f3792fffd6fe9b9c97abe7faa5821a2b7e5a8d080','hex') where version = 20261202000032;
-- 20261202000035_scm_supplier_quota_demo.sql
update public._sqlx_migrations set checksum = decode('da28040952cd35e88a2d3372a959d644f43527f10cce3d278a1bf1c216c02affd51a60195019b7fa13ce45254e3c3a54','hex') where version = 20261202000035;
-- 20261202000043_scm_process_menu_entries.sql
update public._sqlx_migrations set checksum = decode('6ddea49250dd9acc6a931200dde3f23c3b30a73cfa297bcb071067ea4efd6d3834b85cdfe95bd935047d07c9ff4c9573','hex') where version = 20261202000043;
-- 20261202000044_scm_supplier_quality_alert_menu.sql
update public._sqlx_migrations set checksum = decode('1d838cabd9c311b1a6834d2b8d4eb2da5c9c11e9813ac588dd73f5444cee7ff1e5c22be628f44125df14599ad5ff3049','hex') where version = 20261202000044;
-- 20261202000049_scm_inventory_demo_seed.sql
update public._sqlx_migrations set checksum = decode('da28814efb8528e776ecac0856ce852d79ac3eed18922d4d629467c3d517796ca432f25f2b52ea39877a8cae0cfd32a5','hex') where version = 20261202000049;
-- 20261202000053_fix_scm_menu_global.sql
update public._sqlx_migrations set checksum = decode('e75f2abc09dee97ab9c29e78008a9579cac53f76db9cb2d530aadbcdcd7133049a38aebc858f4c94d69f80504a8782b1','hex') where version = 20261202000053;
-- 20261202000072_scm_declared_permission_codes.sql
update public._sqlx_migrations set checksum = decode('149e921934788e9286cdb4853bea7af2d45c75fd23c6cc044ddd95c0bd29a45457644662ab0c3e2705bb1a6c738dcf92','hex') where version = 20261202000072;
-- 20261202000100_scm_purge_demo_seed_data.sql
update public._sqlx_migrations set checksum = decode('23564b4f4fccb4c5da1078af091556c9cdd857b36db74abbecaea16b065748de04cc61a9a0748636734073b1ec707eab','hex') where version = 20261202000100;
-- 20261202000101_scm_purchase_anomalies_menu.sql
update public._sqlx_migrations set checksum = decode('eeba310d85e2cdd25c37d9445fd73ce7b933b3cd689c6a67c2259ebc7d2354feaeae5490a2cd4b8ef9484a63a2eaf58e','hex') where version = 20261202000101;
-- 20261202000200_core_doc_shares_checkouts.sql
update public._sqlx_migrations set checksum = decode('cb3fece63bb11335b41d09cb6c557d02c6ac8f29b5afc6688388ad9cde2a74aec1eeb3638ff5fd445a288ba6fc489cf8','hex') where version = 20261202000200;
-- 20261202000700_monitor_threshold_permissions.sql
update public._sqlx_migrations set checksum = decode('212bb30c3f579492e0d624ba34adb84779492a4a51c367d07af93c9f9f7018cf26305f25317faa6ba9da973c99c9821c','hex') where version = 20261202000700;
-- 20261202000800_crm_menu_permission_alias_reenforce.sql
update public._sqlx_migrations set checksum = decode('c4754913d6572f1a8b53b08a0f7fb656e6c38237865f8fb06eca0456178759702565857bf4b558771027e067aecb1d53','hex') where version = 20261202000800;
-- 20261202000900_status_check_value_set_corrections.sql
update public._sqlx_migrations set checksum = decode('c757a194da453140c244fd3ac751a70e163f5e4dc23171e3a1f360db957e6cd4587b016676fe4e1115d6e6a08be8d3b5','hex') where version = 20261202000900;
-- 20261202000910_qms_defect_codes_seed.sql
update public._sqlx_migrations set checksum = decode('c5731aa77c8bc9da3b560a0ea51b9458cc2e53e28b68fa33f7eaf5e26e0282c0a1978ac30e2525bf4abbbe4d34e1c9f8','hex') where version = 20261202000910;
-- 20261202001000_scm_fine_codes_backfill_grants.sql
update public._sqlx_migrations set checksum = decode('8b82be562008c3446676e8ad328d65ddba9a67f9da59fe3c4a669c3620f84be9355927e76be168bf2b268c62b14fe8ff','hex') where version = 20261202001000;
-- 20261202001100_qms_defect_read_code.sql
update public._sqlx_migrations set checksum = decode('e650ec50272251bfcf6f7bc3671a7a997e74b62e24c4b1bb756a809760dc6b4558e5ab39dc3eecfb845e08d0e91ac5c1','hex') where version = 20261202001100;
-- 20261202120000_supplier_category_normalize_direct_material.sql
update public._sqlx_migrations set checksum = decode('a726473c529d325515981b88b804caa25ca545aba23d40de8b6ffd0d18080069f01cabc1cd9f3d5484293a2061d83d90','hex') where version = 20261202120000;
-- 20261203130000_iam_users_read_dead_code_cleanup.sql
update public._sqlx_migrations set checksum = decode('c7e945ff56d0a4a23a70ff80660957ee402223c3815422877edba8497a321e9b2126ed135fe0cef7e75acccd365e56de','hex') where version = 20261203130000;
-- 20261203132000_monitor_thresholds_menu.sql
update public._sqlx_migrations set checksum = decode('020d18e2b4b8f86322f5b33f55d72953f3c5f1e25d4c0e5126b0c89b5b2801c327d2c50f9b1ade49619f7b0860561688','hex') where version = 20261203132000;
-- 20261203140000_naive_timestamp_to_timestamptz.sql
update public._sqlx_migrations set checksum = decode('a7335056654aa46f32faa45d060fbe20c91a667441b54b478dda00d9aa49b335fb4ad7969e99f16a9b1e8efad7103f30','hex') where version = 20261203140000;
-- 20261203160000_wms_inbound_orders_order_date_not_null.sql
update public._sqlx_migrations set checksum = decode('dde368d73c9fcb3161f73ddf1775d74410292c4530a460dd86114ac5684f0453d364a59adcbb513e19d569e3b107fe3c','hex') where version = 20261203160000;
-- 20261203170000_doc_checkouts_relocate_collaborator_owner.sql
update public._sqlx_migrations set checksum = decode('b72cf6cde404dfad0b1bef2013b6d9d53c9b17b8d4e4f088aef1ac0209156118addaccc0925202f92ea1ec40b6ea409b','hex') where version = 20261203170000;
-- 20261204100000_bi_report_status_enum_drop.sql
update public._sqlx_migrations set checksum = decode('13647bcc651e6dbe62e65fd49fa2026c969ff713e057efc8176b35f641ee94e9e62b4b6f5ca59492f8d7435109f96aa4','hex') where version = 20261204100000;
-- 20261204120000_qms_scope_write_permissions.sql
update public._sqlx_migrations set checksum = decode('55cfa825854f2e0e11acd4a4053d97a8be468197fc211e4d7e5ef42e6ad11ecf17313dbe59158804968df725df0e965e','hex') where version = 20261204120000;
-- 20261204130000_qms_sync_read_permission.sql
update public._sqlx_migrations set checksum = decode('27e4d3068050c572a066034964f834c43376373a2989918ee4a9861b241ae5828bcec9e7aa0757ea5fec3cded45bd8ce','hex') where version = 20261204130000;
-- 20261204140000_crm_scope_write_permissions.sql
update public._sqlx_migrations set checksum = decode('c7dac59880f4b3735a0cacb788cb02c003f6fb78276219ef44769feed7b03884c01a650fb987b2d334ece7f48590d22f','hex') where version = 20261204140000;
-- 20261204150000_scm_scope_write_permissions.sql
update public._sqlx_migrations set checksum = decode('8212864eb9531be5fc002d4c3aead8ae40a01d596057ec8867e27a948bff9018b43fac6110d4991cf8a2783ef7e5ae0f','hex') where version = 20261204150000;
-- 20261204160000_srm_scope_write_permissions.sql
update public._sqlx_migrations set checksum = decode('d5b1787b2993b18f8f4737ea954d9c76ba2b78c4b4ae06e8f197a9d9a41b5fc523dbfdcf1a975c02183aafff5c88f33e','hex') where version = 20261204160000;
-- 20261204170000_wms_scope_write_permissions.sql
update public._sqlx_migrations set checksum = decode('420dc6a22c1d284516a2a60cf19d753aaab90d0fe02c0bf91081cb106fd3321058d35ce6288ee905a173cbaa57edfefc','hex') where version = 20261204170000;
-- 20261204180000_pm_scope_write_permissions.sql
update public._sqlx_migrations set checksum = decode('f2659cde8e12d929df315708c93016e5438b3862d8a4f0dd05a59e68c52d57645b5709e9ed1c3697882f933ea58f153d','hex') where version = 20261204180000;
-- 20261204181000_pm_scope_read_permissions.sql
update public._sqlx_migrations set checksum = decode('58ad0e31e3baa084186bc96977f68aabf9adc5639a36dfc7c0f2d832ce9517e7b04234f455c7441617aaa011eddac757','hex') where version = 20261204181000;
-- 20261204190000_tms_scope_write_permissions.sql
update public._sqlx_migrations set checksum = decode('7989a19ebb5495bb5917f373556d85b66a193f12f80de00fc2b7e94f84b6920aabf256d027e07b30d6b5fc7f9a246e4e','hex') where version = 20261204190000;
-- 20261204191000_pdm_scope_write_permissions.sql
update public._sqlx_migrations set checksum = decode('733c4ff7b4504fbf9da712309e7152380ffefcc30f7212cc0baaa0b103d9834eba002b751e1835aaf15f3a8bd504c516','hex') where version = 20261204191000;

commit;
