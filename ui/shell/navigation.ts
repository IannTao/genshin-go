//! Navigation metadata shared by the TSX shell and its page registry.

import {
  ICON_DATABASE,
  ICON_GAMEPAD,
  ICON_HOME,
  ICON_PACKAGE,
  ICON_PUZZLE,
  ICON_SETTINGS,
  ICON_SPARKLES,
  ICON_TROPHY,
  ICON_USER,
  ICON_USERS,
} from "../design/icons";

export type PageKey =
  | "home"
  | "game"
  | "account"
  | "profile"
  | "wishes"
  | "inventory"
  | "achievements"
  | "encyclopedia"
  | "plugins"
  | "settings";

export interface PageMeta {
  key: PageKey;
  testID: string;
  label: string;
  icon: string;
}

export const PAGES: Record<PageKey, PageMeta> = {
  home: { key: "home", testID: "nav-home", label: "首页", icon: ICON_HOME },
  game: { key: "game", testID: "nav-game", label: "游戏管理", icon: ICON_GAMEPAD },
  account: { key: "account", testID: "nav-account", label: "账号管理", icon: ICON_USER },
  profile: { key: "profile", testID: "nav-profile", label: "已拥有角色", icon: ICON_USERS },
  wishes: { key: "wishes", testID: "nav-wishes", label: "祈愿分析", icon: ICON_SPARKLES },
  inventory: { key: "inventory", testID: "nav-inventory", label: "背包仓库", icon: ICON_PACKAGE },
  achievements: {
    key: "achievements",
    testID: "nav-achievements",
    label: "成就管理",
    icon: ICON_TROPHY,
  },
  encyclopedia: {
    key: "encyclopedia",
    testID: "nav-encyclopedia",
    label: "游戏资料库",
    icon: ICON_DATABASE,
  },
  plugins: { key: "plugins", testID: "nav-plugins", label: "插件管理", icon: ICON_PUZZLE },
  settings: { key: "settings", testID: "nav-settings", label: "系统设置", icon: ICON_SETTINGS },
};

/** Sidebar main navigation order (account card and Settings sit at the bottom). */
export const MAIN_PAGES: readonly PageMeta[] = [
  PAGES.home,
  PAGES.game,
  PAGES.profile,
  PAGES.wishes,
  PAGES.inventory,
  PAGES.achievements,
  PAGES.encyclopedia,
  PAGES.plugins,
];

export function isPageKey(value: string): value is PageKey {
  return value in PAGES;
}
