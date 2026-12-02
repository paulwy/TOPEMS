# 状态词表候选清单（代码反推）

> 生成时间：2026-12-02T08:58:17.908Z；脚本：`scripts/audit-status-vocabulary.mjs`
>
> 用途：库内 status CHECK 约束只保留有实测依据的部分（B1 批次1 borrowed 档已撤回）。
> 本清单给业务确认各域真实状态值，确认后重跑 `scripts/gen-status-check-constraints.py` 生成有依据的约束。
> 「库内已覆盖」= 该值出现在同 schema 至少一条 status 约束里；不等于该列约束正确。

## 汇总

- 前端：41 个域、497 个不同值
- 后端：28 个服务、675 个不同值
- 代码用到但库内无任何约束覆盖的值：939 个（前端+后端合计）

## 前端词表

| 域 | 值数 | 出现次数 | 库内未覆盖 |
|---|---|---|---|
| admin | 15 | 44 | 15（该 schema 无任何 status 约束） |
| ai | 5 | 16 | 4 |
| aps | 21 | 54 | 21（该 schema 无任何 status 约束） |
| asset | 6 | 12 | 6（该 schema 无任何 status 约束） |
| automation | 6 | 10 | 6（该 schema 无任何 status 约束） |
| bi | 2 | 6 | 2（该 schema 无任何 status 约束） |
| common | 6 | 25 | 6（该 schema 无任何 status 约束） |
| crm | 16 | 39 | 5 |
| desktop | 1 | 3 | 1（该 schema 无任何 status 约束） |
| doc | 3 | 14 | 3（该 schema 无任何 status 约束） |
| ehs | 19 | 31 | 14 |
| erp | 29 | 64 | 25 |
| finance | 18 | 40 | 11 |
| gis | 1 | 8 | 1（该 schema 无任何 status 约束） |
| hrm | 17 | 45 | 12 |
| iam | 1 | 2 | 0 |
| im | 1 | 1 | 1（该 schema 无任何 status 约束） |
| integration | 8 | 24 | 4 |
| lims | 12 | 28 | 12（该 schema 无任何 status 约束） |
| master | 10 | 15 | 10（该 schema 无任何 status 约束） |
| mes | 35 | 117 | 25 |
| mobile | 10 | 59 | 6 |
| monitor | 9 | 27 | 9（该 schema 无任何 status 约束） |
| notification | 4 | 6 | 4（该 schema 无任何 status 约束） |
| oa | 4 | 5 | 4（该 schema 无任何 status 约束） |
| pdm | 16 | 51 | 13 |
| pm | 12 | 43 | 12 |
| qms | 28 | 110 | 13 |
| rd | 9 | 14 | 9（该 schema 无任何 status 约束） |
| report | 1 | 1 | 1（该 schema 无任何 status 约束） |
| scm | 22 | 101 | 19 |
| shared | 5 | 12 | 5（该 schema 无任何 status 约束） |
| srm | 21 | 66 | 14 |
| system | 6 | 9 | 6（该 schema 无任何 status 约束） |
| templates | 7 | 15 | 7（该 schema 无任何 status 约束） |
| ticket | 3 | 4 | 0 |
| tms | 14 | 35 | 8 |
| ui | 7 | 26 | 7（该 schema 无任何 status 约束） |
| web-shared | 64 | 420 | 64（该 schema 无任何 status 约束） |
| wms | 15 | 53 | 14 |
| workflow | 8 | 33 | 8（该 schema 无任何 status 约束） |

<details><summary>展开明细</summary>

### admin

**active**(12)、**success**(5)、**healthy**(4)、**all**(3)、**resolved**(3)、**running**(3)、**pending**(2)、**acknowledged**(2)、**escalated**(2)、**denied**(2)、**invited**(2)、**degraded**(1)、**failed**(1)、**trial**(1)、**expired**(1)

### ai

active(8)、**success**(3)、**completed**(2)、**pending**(2)、**processing**(1)

### aps

**cancelled**(14)、**released**(4)、**completed**(4)、**pending_approval**(3)、**draft**(3)、**requisitioned**(3)、**allocated**(2)、**approved**(2)、**in_progress**(2)、**running**(2)、**pending**(2)、**available**(2)、**calculated**(2)、**validated**(2)、**maintenance**(1)、**consumed**(1)、**shortage**(1)、**sourced**(1)、**satisfied**(1)、**adopted**(1)、**superseded**(1)

### asset

**in_use**(3)、**active**(2)、**maintenance**(2)、**idle**(2)、**retired**(2)、**disposed**(1)

### automation

**enabled**(4)、**draft**(2)、**failed**(1)、**timeout**(1)、**running**(1)、**pending**(1)

### bi

**draft**(5)、**published**(1)

### common

**current**(7)、**completed**(6)、**uploading**(5)、**paused**(4)、**pending**(2)、**error**(1)

### crm

active(7)、completed(4)、pending(4)、**draft**(4)、**issued**(3)、cancelled(3)、inactive(2)、archived(2)、paid(2)、**confirmed**(2)、**generated**(1)、**overdue**(1)、accepted(1)、rejected(1)、approved(1)、processing(1)

### desktop

**fulfilled**(3)

### doc

**published**(12)、**draft**(1)、**archived**(1)

### ehs

active(5)、completed(4)、**valid**(2)、**in_progress**(2)、**planned**(2)、ongoing(2)、**maintenance**(2)、**effective**(1)、**identified**(1)、**controlled**(1)、**eliminated**(1)、pending(1)、**reported**(1)、**rectifying**(1)、**pending_verification**(1)、**closed**(1)、suspected(1)、**confirmed**(1)、**suspended**(1)

### erp

**success**(10)、**draft**(8)、active(5)、**approved**(4)、pending(3)、**in_stock**(3)、**submitted**(3)、**failed**(2)、**all**(2)、**low_stock**(2)、**out_of_stock**(2)、**pending_approval**(2)、**posted**(2)、**published**(1)、**warning**(1)、**completed**(1)、confirmed(1)、**shipped**(1)、**cancelled**(1)、**delivered**(1)、inactive(1)、**obsolete**(1)、**partially_received**(1)、**received**(1)、**ordered**(1)、**overdue**(1)、**available**(1)、**in_use**(1)、**maintenance**(1)

### finance

active(8)、**posted**(4)、completed(3)、approved(3)、draft(2)、pending(2)、**disabled**(2)、**all**(2)、**received**(2)、overdue(2)、**fulfilled**(2)、submitted(2)、**calculating**(1)、**published**(1)、**closed**(1)、**open**(1)、**closing**(1)、**partial_received**(1)

### gis

**active**(8)

### hrm

active(11)、pending(8)、**normal**(3)、inactive(3)、**draft**(3)、completed(3)、**leave**(2)、**calculated**(2)、**paid**(2)、archived(1)、**probation**(1)、**resigned**(1)、**approved**(1)、**rejected**(1)、**success**(1)、**in_review**(1)、**failed**(1)

### iam

active(2)

### im

**failed**(1)

### integration

active(5)、success(5)、failed(5)、**error**(4)、**syncing**(2)、inactive(1)、**synced**(1)、**connected**(1)

### lims

**completed**(6)、**all**(5)、**in_progress**(4)、**failed**(3)、**active**(2)、**pending**(2)、**normal**(1)、**printed**(1)、**scanned**(1)、**ongoing**(1)、**received**(1)、**confirmed**(1)

### master

**active**(3)、**rejected**(2)、**draft**(2)、**proposed**(2)、**confirmed**(1)、**pending**(1)、**paid**(1)、**success**(1)、**approved**(1)、**deleted**(1)

### mes

in_progress(13)、completed(11)、active(10)、pending(10)、**maintenance**(5)、**fulfilled**(5)、running(4)、**idle**(4)、inactive(4)、**draft**(4)、released(4)、**error**(4)、**approved**(3)、paused(3)、**loading**(3)、**submitted**(3)、**fault**(2)、**processing**(2)、**connected**(2)、**connecting**(2)、**reconnecting**(2)、**qualified**(2)、**all**(2)、cancelled(2)、**normal**(1)、**warning**(1)、**issued**(1)、**confirmed**(1)、**returned**(1)、**in_use**(1)、**abnormal**(1)、**delayed**(1)、scheduled(1)、**passed**(1)、**failed**(1)

### mobile

completed(15)、pending(9)、**checked_in**(9)、**current**(7)、**not_checked_in**(7)、**checked_out**(4)、in_progress(4)、**paused**(2)、**passed**(1)、failed(1)

### monitor

**active**(7)、**resolved**(6)、**healthy**(5)、**all**(2)、**acknowledged**(2)、**degraded**(2)、**unhealthy**(1)、**warning**(1)、**error**(1)

### notification

**healthy**(3)、**active**(1)、**inactive**(1)、**draft**(1)

### oa

**scheduled**(2)、**published**(1)、**draft**(1)、**in_progress**(1)

### pdm

active(11)、**draft**(5)、**completed**(5)、**approved**(4)、**all**(4)、**in_progress**(4)、**pending**(3)、**planning**(3)、inactive(3)、**reviewing**(2)、**review**(2)、**implemented**(1)、**rejected**(1)、**published**(1)、archived(1)、**cancelled**(1)

### pm

**completed**(14)、**active**(10)、**pending**(5)、**paid**(2)、**overdue**(2)、**all**(2)、**in_use**(2)、**available**(2)、**pending_approval**(1)、**inactive**(1)、**backlog**(1)、**review**(1)

### qms

in_progress(16)、cancelled(16)、completed(15)、closed(13)、open(7)、verified(5)、**resolved**(4)、pending(3)、**all**(3)、active(3)、rejected(2)、**planned**(2)、**info**(2)、**default**(2)、**investigating**(2)、**draft**(2)、**rectified**(2)、**pending_audit**(1)、**scheduled**(1)、containment(1)、root_cause(1)、permanent_action(1)、in_design(1)、in_pilot(1)、in_production(1)、**warning**(1)、**d1**(1)、**contained**(1)

### rd

**completed**(4)、**success**(2)、**running**(2)、**closed**(1)、**all**(1)、**draft**(1)、**approved**(1)、**failed**(1)、**passed**(1)

### report

**completed**(1)

### scm

**pending**(24)、draft(13)、**active**(11)、approved(11)、**waived**(5)、**done**(5)、**verified**(4)、**completed**(4)、**open**(4)、**confirmed**(3)、cancelled(2)、**negotiating**(2)、**resolved**(2)、**arrived**(2)、**shipped**(2)、**caution**(1)、**passed**(1)、**failed**(1)、**rejected**(1)、**released**(1)、**expired**(1)、**shortlisted**(1)

### shared

**healthy**(4)、**warning**(3)、**beta**(3)、**absent**(1)、**new**(1)

### srm

active(14)、**pending**(6)、draft(5)、**submitted**(5)、**completed**(5)、published(3)、**evaluating**(3)、**opened**(3)、in_progress(3)、**processing**(3)、inactive(3)、**bidding**(2)、awarded(2)、**rejected**(2)、**all**(1)、**expired**(1)、**terminated**(1)、**delivered**(1)、cancelled(1)、**accepted**(1)、**shipped**(1)

### system

**active**(4)、**success**(1)、**failed**(1)、**error**(1)、**warning**(1)、**partial**(1)

### templates

**completed**(6)、**active**(3)、**in_progress**(2)、**pending**(1)、**cancelled**(1)、**inactive**(1)、**paused**(1)

### ticket

in_progress(2)、open(1)、resolved(1)

### tms

active(8)、**cancelled**(5)、**in_transit**(4)、inactive(3)、**pending**(3)、**retired**(2)、suspended(2)、**delivered**(2)、maintenance(1)、**on_leave**(1)、rejected(1)、blacklisted(1)、**closed**(1)、**deprecated**(1)

### ui

**running**(13)、**uploading**(4)、**warning**(3)、**idle**(2)、**error**(2)、**pending**(1)、**success**(1)

### web-shared

**online**(71)、**pending**(59)、**active**(39)、**running**(34)、**draft**(25)、**success**(16)、**loaded**(13)、**error**(11)、**healthy**(10)、**failed**(10)、**normal**(9)、**completed**(9)、**fulfilled**(7)、**starting**(7)、**loading**(6)、**installing**(6)、**firing**(6)、**paused**(4)、**in_progress**(4)、**closed**(4)、**resolved**(4)、**disabled**(4)、**scaling**(4)、**open**(3)、**passed**(3)、**not_checked_in**(3)、**scheduled**(2)、**valid**(2)、**in_stock**(2)、**inactive**(2)、**offline**(2)、**pong**(2)、**unhealthy**(2)、**acknowledged**(2)、**slow**(2)、**good**(2)、**deploying**(2)、**identified**(1)、**planned**(1)、**suspected**(1)、**ongoing**(1)、**archived**(1)、**available**(1)、**on_track**(1)、**proposed**(1)、**compliant**(1)、**sent**(1)、**delivered**(1)、**planning**(1)、**done**(1)、**connected**(1)、**escalated**(1)、**pass**(1)、**fail**(1)、**warn**(1)、**critical**(1)、**fast**(1)、**idle**(1)、**detecting**(1)、**reloading**(1)、**installed**(1)、**timeout**(1)、**synced**(1)、**syncing**(1)

### wms

pending(9)、**completed**(7)、**confirmed**(5)、**received**(5)、**shipped**(4)、**cancelled**(4)、**picking**(3)、**in_progress**(3)、**draft**(3)、**receiving**(2)、**picked**(2)、**packing**(2)、**planned**(2)、**quality_check**(1)、**created**(1)

### workflow

**pending**(11)、**completed**(6)、**running**(4)、**rejected**(3)、**all**(3)、**approved**(2)、**current**(2)、**active**(2)

</details>

## 后端词表

| 域 | 值数 | 出现次数 | 库内未覆盖 |
|---|---|---|---|
| ai | 17 | 39 | 16 |
| analytics | 8 | 16 | 4 |
| communication | 10 | 23 | 10（该 schema 无任何 status 约束） |
| crm | 29 | 109 | 17 |
| ehs | 33 | 82 | 25 |
| erp | 62 | 239 | 51 |
| finance | 47 | 237 | 26 |
| gis | 7 | 17 | 7（该 schema 无任何 status 约束） |
| hrm | 30 | 130 | 22 |
| integration | 12 | 76 | 7 |
| lims | 28 | 56 | 28（该 schema 无任何 status 约束） |
| master-data | 36 | 74 | 36（该 schema 无任何 status 约束） |
| mes | 59 | 223 | 47 |
| mobile | 22 | 68 | 13 |
| monitor | 9 | 27 | 9（该 schema 无任何 status 约束） |
| pdm | 14 | 45 | 12 |
| plugin-registry | 4 | 7 | 4（该 schema 无任何 status 约束） |
| pm | 33 | 142 | 30 |
| portal | 20 | 46 | 20（该 schema 无任何 status 约束） |
| qms | 21 | 79 | 7 |
| rd | 26 | 90 | 26（该 schema 无任何 status 约束） |
| scm | 40 | 393 | 33 |
| server | 3 | 3 | 3（该 schema 无任何 status 约束） |
| srm | 21 | 91 | 12 |
| ticket | 6 | 17 | 0 |
| tms | 11 | 22 | 5 |
| unified-core | 26 | 149 | 26（该 schema 无任何 status 约束） |
| wms | 41 | 197 | 36 |

<details><summary>展开明细</summary>

### ai

**ready**(9)、active(5)、**processed**(4)、**error**(3)、**pending**(3)、**success**(2)、**ok**(2)、**failed**(2)、**investigating**(1)、**empty**(1)、**processing**(1)、**healthy**(1)、**degraded**(1)、**skipped**(1)、**running**(1)、**completed**(1)、**disabled**(1)

### analytics

active(5)、failed(2)、completed(2)、**success**(2)、**published**(2)、running(1)、**pending**(1)、**paused**(1)

### communication

**pending**(6)、**failed**(5)、**active**(4)、**synced**(2)、**offline**(1)、**sending**(1)、**sent**(1)、**paused**(1)、**delivered**(1)、**expired**(1)

### crm

active(15)、success(13)、**draft**(10)、pending(9)、completed(9)、inactive(6)、cancelled(5)、approved(5)、paid(4)、**open**(4)、archived(4)、**scheduled**(3)、rejected(3)、**none**(2)、**shipped**(2)、**in_progress**(2)、**signed**(1)、**closed**(1)、**overdue**(1)、**expired**(1)、**terminated**(1)、**deleted**(1)、**won**(1)、**lost**(1)、accepted(1)、processing(1)、**generated**(1)、**healthy**(1)、**degraded**(1)

### ehs

completed(13)、**in_progress**(6)、active(6)、**cancelled**(5)、**reported**(4)、**closed**(4)、pending(4)、**verified**(3)、**scheduled**(2)、**planned**(2)、draft(2)、ongoing(2)、inactive(2)、archived(2)、**pending_approval**(2)、**rectifying**(2)、**pending_verification**(2)、**rejected**(2)、**resolved**(2)、**identified**(2)、**investigating**(1)、**treating**(1)、**rectified**(1)、**maintenance**(1)、**restricted**(1)、**submitted**(1)、**open**(1)、**assessed**(1)、**controlled**(1)、failed(1)、**valid**(1)、**expired**(1)、**revoked**(1)

### erp

active(49)、pending(26)、**draft**(13)、**approved**(11)、inactive(8)、confirmed(7)、**cancelled**(7)、**in_use**(6)、**available**(6)、**maintenance**(5)、rejected(5)、archived(5)、**success**(5)、**completed**(5)、**published**(4)、**failed**(4)、**healthy**(4)、**out_of_stock**(3)、**in_stock**(3)、**in_progress**(3)、**detected**(3)、pending_destruction(3)、**paid**(3)、**retired**(2)、**posted**(2)、disputed(2)、eliminated(2)、**running**(2)、**resolved**(2)、**auto_resolved**(2)、**pending_review**(2)、destroyed(2)、**open**(2)、**restored**(2)、**unavailable**(2)、**idle**(1)、**normal**(1)、**abnormal**(1)、**disabled**(1)、**error**(1)、**s**(1)、unmatched(1)、**expired**(1)、**scrapped**(1)、**transferred**(1)、**blacklisted**(1)、**starting**(1)、**matched**(1)、**depreciated**(1)、**assigned**(1)、**verified**(1)、**closed**(1)、**partially_failed**(1)、**compensating**(1)、**compensated**(1)、**sent**(1)、**occupied**(1)、**low_stock**(1)、**discontinued**(1)、**released**(1)、**shipped**(1)、**degraded**(1)

### finance

draft(22)、approved(22)、**unpaid**(22)、pending(21)、active(15)、rejected(10)、completed(9)、cancelled(9)、submitted(8)、**matched**(8)、**diff**(8)、**posted**(7)、**x**(6)、**open**(5)、inactive(5)、**confirmed**(4)、written_off(4)、**unmatched**(4)、resolved(3)、archived(3)、**locked**(3)、**linked**(3)、**closed**(3)、**sent**(2)、**success**(2)、processing(2)、acknowledged(2)、paid(2)、**disputed**(2)、issued(2)、**verified**(2)、**recognized**(2)、failed(1)、frozen(1)、exhausted(1)、**reimbursed**(1)、**suppressed**(1)、**running**(1)、**suspended**(1)、**error**(1)、**in_progress**(1)、overdue(1)、**manual**(1)、**accepted**(1)、**calculated**(1)、rolled_back(1)、**closing**(1)

### gis

**active**(9)、**inactive**(2)、**online**(2)、**published**(1)、**processed**(1)、**completed**(1)、**unknown**(1)

### hrm

active(33)、pending(14)、**draft**(11)、**approved**(10)、completed(8)、**rejected**(7)、**paid**(7)、inactive(5)、**calculated**(4)、**late**(3)、**submitted**(3)、**in_progress**(3)、**early_leave**(2)、**normal**(2)、**scheduled**(2)、**published**(2)、**executed**(1)、expired(1)、terminated(1)、cancelled(1)、**open**(1)、**applied**(1)、**closed**(1)、**on_time**(1)、**absent**(1)、**registered**(1)、**attended**(1)、**failed**(1)、archived(1)、**healthy**(1)

### integration

failed(25)、pending(13)、active(11)、success(6)、**retrying**(5)、**in_progress**(3)、**completed**(3)、inactive(3)、**processing**(3)、**max_retries_exceeded**(2)、**running**(1)、**synced**(1)

### lims

**completed**(8)、**pending**(5)、**received**(4)、**testing**(4)、**cancelled**(3)、**in_progress**(3)、**success**(2)、**normal**(2)、**calibration**(2)、**maintenance**(2)、**disabled**(2)、**calibrated**(2)、**destroyed**(2)、**parsed**(1)、**parse_failed**(1)、**collected**(1)、**active**(1)、**healthy**(1)、**sample_received**(1)、**evaluated**(1)、**approved**(1)、**draft**(1)、**assigned**(1)、**unused**(1)、**registered**(1)、**stored**(1)、**retrieved**(1)、**disposed**(1)

### master-data

**active**(11)、**pending**(8)、**running**(5)、**rejected**(3)、**completed**(3)、**rolled_back**(3)、**draft**(3)、**expired**(2)、**cancelled**(2)、**paused**(2)、**in_progress**(2)、**published**(2)、**approved**(2)、**propagated**(2)、**applied**(2)、**failed**(2)、**confirmed**(1)、**invoiced**(1)、**paid**(1)、**overdue**(1)、**open**(1)、**investigating**(1)、**resolved**(1)、**closed**(1)、**tested**(1)、**lagging**(1)、**planned**(1)、**deprecated**(1)、**retired**(1)、**skipped**(1)、**passed**(1)、**warning**(1)、**verified**(1)、**inactive**(1)、**blacklisted**(1)、**merged**(1)

### mes

completed(23)、active(22)、in_progress(20)、pending(17)、cancelled(12)、inactive(10)、**detected**(9)、**draft**(9)、**approved**(8)、released(6)、**pending_approval**(6)、running(4)、**rejected**(4)、**allocated**(4)、available(4)、**normal**(4)、**calculated**(3)、**validated**(3)、**abnormal**(3)、**needs_repair**(3)、paused(3)、**fail**(3)、**confirmed**(2)、**maintenance**(2)、**adopted**(2)、**scrapped**(2)、**passed**(2)、transferred(2)、**open**(1)、**consumed**(1)、**superseded**(1)、**idle**(1)、**fault**(1)、**obsolete**(1)、**returned**(1)、**requisitioned**(1)、**sourced**(1)、**satisfied**(1)、**shortage**(1)、**closed**(1)、**planned**(1)、scheduled(1)、**inspecting**(1)、**failed**(1)、**rework**(1)、**concession_received**(1)、**pass**(1)、**qualified**(1)、**submitted**(1)、**reworking**(1)、**archived**(1)、**overloaded**(1)、**partially_available**(1)、**issued**(1)、**partially_used**(1)、**exhausted**(1)、**fulfilled**(1)、**healthy**(1)、**degraded**(1)

### mobile

pending(13)、completed(12)、sent(5)、**open**(4)、active(4)、**synced**(4)、failed(4)、**approved**(3)、in_progress(3)、**done**(3)、**rejected**(2)、expired(1)、revoked(1)、**normal**(1)、**unknown**(1)、**draft**(1)、**pending_review**(1)、**archived**(1)、cancelled(1)、**ok**(1)、**syncing**(1)、**uploading**(1)

### monitor

**healthy**(9)、**warning**(4)、**critical**(4)、**active**(2)、**resolved**(2)、**down**(2)、**degraded**(2)、**acknowledged**(1)、**suppressed**(1)

### pdm

active(15)、**draft**(11)、**running**(3)、inactive(3)、**cancelled**(2)、**pending_approval**(2)、**published**(2)、**pending**(1)、**approved**(1)、**rejected**(1)、**implemented**(1)、**closed**(1)、**withdrawn**(1)、**completed**(1)

### plugin-registry

**completed**(4)、**running**(1)、**stopped**(1)、**x**(1)

### pm

**pending**(27)、**completed**(17)、**draft**(16)、**active**(14)、**approved**(8)、**in_progress**(7)、closed(6)、**cancelled**(5)、**rejected**(5)、**open**(5)、**passed**(4)、**failed**(3)、**review**(3)、**unread**(2)、**pending_approval**(2)、**paid**(1)、**unpaid**(1)、**read**(1)、**s**(1)、**paused**(1)、**resolved**(1)、**overdue**(1)、**backlog**(1)、**generated**(1)、**available**(1)、**in_use**(1)、**maintenance**(1)、**retired**(1)、identified(1)、mitigated(1)、**todo**(1)、**done**(1)、**blocked**(1)

### portal

**open**(16)、**pending**(4)、**running**(4)、**healthy**(3)、**x**(2)、**ok**(2)、**resolved**(2)、**not_found**(1)、**unread**(1)、**s**(1)、**new**(1)、**under_review**(1)、**approved**(1)、**rejected**(1)、**active**(1)、**deprecated**(1)、**sunset**(1)、**unsupported**(1)、**closed**(1)、**cancelled**(1)

### qms

completed(17)、in_progress(16)、pending(9)、rejected(4)、open(4)、**resolved**(4)、approved(3)、verified(3)、closed(3)、cancelled(3)、**pending_audit**(3)、**s**(1)、**draft**(1)、**scheduled**(1)、**passed**(1)、containment(1)、root_cause(1)、permanent_action(1)、**healthy**(1)、acknowledged(1)、active(1)

### rd

**completed**(17)、**in_progress**(8)、**active**(8)、**pending**(7)、**draft**(6)、**approved**(5)、**delayed**(5)、**planned**(4)、**achieved**(4)、**cancelled**(3)、**not_started**(3)、**planning**(3)、**paused**(2)、**closed**(2)、**rejected**(2)、**failed**(1)、**testing**(1)、**archived**(1)、**pending_approval**(1)、**inactive**(1)、**open**(1)、**resolved**(1)、**submitted**(1)、**under_review**(1)、**released**(1)、**running**(1)

### scm

**pending**(77)、draft(35)、**active**(35)、approved(34)、**completed**(22)、**open**(17)、**frozen**(16)、**rejected**(15)、**failed**(15)、**received**(13)、**submitted**(12)、**arrived**(12)、**done**(12)、**inactive**(10)、cancelled(9)、**confirmed**(8)、**passed**(6)、**closed**(5)、**released**(4)、declined(3)、**waived**(3)、**shortlisted**(3)、**receiving**(2)、**shipped**(2)、quoted(2)、invited(2)、**success**(2)、**in_progress**(2)、**resolved**(2)、**expired**(2)、**converted**(2)、**deleted**(1)、calculated(1)、**reviewing**(1)、**signed**(1)、**terminated**(1)、**renewed**(1)、**running**(1)、**healthy**(1)、**degraded**(1)

### server

**ok**(1)、**canceled**(1)、**none**(1)

### srm

active(27)、**pending**(13)、**completed**(10)、draft(10)、**deleted**(4)、awarded(4)、**success**(4)、published(3)、**rejected**(2)、inactive(2)、archived(2)、**submitted**(1)、**opened**(1)、**evaluated**(1)、in_progress(1)、closed(1)、cancelled(1)、**pending_approval**(1)、**approved**(1)、**blacklisted**(1)、**failed**(1)

### ticket

resolved(4)、open(3)、in_progress(3)、closed(3)、cancelled(2)、pending(2)

### tms

active(5)、**delivered**(4)、**cancelled**(2)、**in_transit**(2)、**pending**(2)、maintenance(2)、rejected(1)、pending_review(1)、suspended(1)、inactive(1)、**draft**(1)

### unified-core

**active**(39)、**pending**(16)、**completed**(16)、**success**(13)、**error**(11)、**running**(10)、**rejected**(7)、**offline**(5)、**failed**(4)、**suspended**(4)、**cancelled**(3)、**inactive**(3)、**archived**(2)、**claimed**(2)、**draft**(2)、**approved**(2)、**deprecated**(1)、**sunset**(1)、**enabled**(1)、**submitted**(1)、**terminated**(1)、**published**(1)、**deployed**(1)、**delegated**(1)、**invited**(1)、**trial**(1)

### wms

pending(41)、active(28)、**completed**(21)、**confirmed**(9)、**created**(6)、**cancelled**(6)、**partial**(5)、**in_stock**(5)、**qualified**(5)、**in_progress**(5)、**picking**(4)、**unqualified**(4)、**shipped**(4)、**rejected**(4)、inactive(4)、**planned**(3)、**open**(3)、**available**(3)、**received**(3)、**out_stock**(3)、approved(3)、**draft**(3)、**reserved**(2)、**frozen**(2)、**scrapped**(2)、**inspecting**(2)、**full**(2)、**success**(2)、**resolved**(1)、**counted**(1)、**occupied**(1)、**packing**(1)、**shipping**(1)、**applied**(1)、**running**(1)、**failed**(1)、**maintenance**(1)、archived(1)、**assigned**(1)、**picked**(1)、**short_picked**(1)

</details>

