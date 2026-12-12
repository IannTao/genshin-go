# growth.json 数据来源

`growth.json` 是 `growth::GrowthTable` 的编译期基线，由构建期整理的只读数据，不包含站点、图片或网络地址。

- **角色 / 武器 / 敌人等级曲线，圣遗物主副词条档位**：取自 MIT 许可的 [`dvaJi/genshin-data`](https://github.com/dvaJi/genshin-data) 共享表（`src/shared/curves.json`、`src/shared/artifacts.json`），按本 crate 的字段裁剪并去掉无用列；武器曲线额外保留 `families` 中 `GROW_CURVE_ATTACK_101`..`305` 与 `GROW_CURVE_CRITICAL_101`..`301` 的原始曲线族倍率，供按武器命名曲线试算。
- **角色 / 武器累计经验**：取自淘汰旧投影脚本前保存的基线数据；`genshin-data-gen build` 会优先使用 `AnimeGameData` 的官方经验表，本基线仅作为缺失时的编译期回退。角色 91–100 级没有额外经验，基线将 90 级累计值延长到 100 级。
- **95 / 100 级额外消耗**：无主的命星 `104300`，95 级 1 个、100 级 2 个，与游戏内 7/8 阶突破规则一致。
- **卡池历史**：取自 MIT 许可的 [`ky3-studio/ky3-Launcher`](https://github.com/ky3-studio/ky3-Launcher) 简体中文 `GachaEvent.json`，保留 301/302/400/500 四类卡池的版本、顺序、标题、起止时间与 UP 列表。
- **常驻五星**：8 名常驻五星角色与 10 把常驻五星武器的内部 ID。

更新上游数据时重新生成本文件并运行 `cargo test -p genshin-data`；`GrowthTable::validate` 会拒绝等级断档、重复行、空档位、非单调经验与未知卡池类型。
