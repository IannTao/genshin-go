//! The TSX desktop workbench shell: hidden title bar, navigation rail,
//! account card, global notification bar and the routed TSX pages.

import { Scroll, Text, View, colorScheme, effect, reduceMotion, setColorScheme, signal } from "nsh";
import { TitleBar, Tooltip, Button as BaseButton } from "nsh/base";
import {
  NativeAccount,
  NativeHomeGame,
  NativeSettings,
  type AccountSnapshot,
  type HomeGameSnapshot,
  type HomeGameSubscription,
  type SettingsSnapshot,
} from "genshin-go/native";
import {
  Avatar,
  Icon,
  IconButton,
  StatusDot,
  ToastStack,
  focusRing,
} from "../design/components";
import {
  ICON_CHEVRON_DOWN,
  ICON_CHEVRON_RIGHT,
  ICON_COMPASS,
  ICON_MOON,
  ICON_PANEL_LEFT_CLOSE,
  ICON_PANEL_LEFT_OPEN,
  ICON_SUN,
} from "../design/icons";
import {
  CONTROL_HEIGHT,
  NAV_ITEM_HEIGHT,
  RADIUS_CONTROL,
  SIDEBAR_COLLAPSED_WIDTH,
  SIDEBAR_EXPANDED_WIDTH,
  SPACE_1,
  SPACE_2,
  SPACE_3,
  TOPBAR_HEIGHT,
} from "../design/spacing";
import { p, type Tone } from "../design/tokens";
import { BODY, CONTROL, META } from "../design/typography";
import { AccountPage } from "../account/AccountPage";
import { MAIN_PAGES, PAGES, type PageKey } from "./navigation";
import { GlobalNotificationBar } from "./notifications";
import {
  NotificationCenter,
  observeHomeGameSnapshot,
} from "./notification-center";
import { PluginsPage } from "../plugins/PluginsPage";
import { SettingsPage } from "./SettingsPage";
import { UidContext } from "./uid";
import { AchievementsPage } from "../achievements/AchievementsPage";
import { EncyclopediaPage } from "../encyclopedia/EncyclopediaPage";
import { WishesPage } from "../wishes/WishesPage";
import { InventoryPage } from "../inventory/InventoryPage";
import {
  EncyclopediaNavigationContext,
  registerEncyclopediaNavigation,
  type EncyclopediaNavigation,
} from "../encyclopedia/navigation";
import { createEncyclopediaBrowseState } from "../encyclopedia/state";
import {
  createDetailState,
  tabKeyForCategory,
  type DetailState,
  type EncyclopediaRouteEntry,
  type LinkRef,
  type LinkTarget,
} from "../encyclopedia/types";
import { HomePage } from "../home/HomePage";
import { GamePage } from "../game/GamePage";
import { ProfilePage } from "../profile/ProfilePage";

type ThemeKey = "system" | "light" | "dark";

interface AccountSummary {
  title: string;
  subtitle: string;
  tone: Tone;
  statusTitle: string;
  statusSubtitle: string;
}

function asTone(tone: string): Tone {
  switch (tone) {
    case "accent":
    case "positive":
      return "accent";
    case "warning":
      return "warning";
    case "danger":
    case "negative":
      return "danger";
    default:
      return "neutral";
  }
}

function TopBar(props: {
  collapsed: boolean;
  theme: ThemeKey;
  home: () => HomeGameSnapshot;
  applyHome: (action: Promise<HomeGameSnapshot>) => void;
  onToggleSidebar: () => void;
  onToggleTheme: () => void;
}) {
  const dark = () =>
    props.theme === "dark" || (props.theme === "system" && colorScheme() === "dark");
  // `TitleBar` reserves the window controls' own width at the left/right
  // edge where it meets them (Windows' minimize/maximize/close buttons).
  // Do not set `paddingLeft` / `paddingRight` on it: the app's own edge
  // spacing goes on the inner row so the platform inset stays intact.
  return (
    <TitleBar
      testID="launcher-topbar"
      style={{
        height: TOPBAR_HEIGHT,
        minHeight: TOPBAR_HEIGHT,
        flexShrink: 0,
        backgroundColor: p().surface,
      }}
    >
      <View
        testID="launcher-topbar-content"
        style={{
          flex: 1,
          minWidth: 0,
          height: TOPBAR_HEIGHT,
          flexDirection: "row",
          alignItems: "center",
          gap: SPACE_3,
          paddingLeft: SPACE_3,
          paddingRight: SPACE_3,
        }}
      >
        <IconButton
          testID="launcher-sidebar-toggle"
          icon={props.collapsed ? ICON_PANEL_LEFT_OPEN : ICON_PANEL_LEFT_CLOSE}
          label={props.collapsed ? "展开侧栏" : "收起侧栏"}
          tooltip={props.collapsed ? "展开侧栏" : "收起侧栏"}
          expanded={!props.collapsed}
          onPress={props.onToggleSidebar}
        />
        <View
          testID="launcher-brand"
          style={{
            flexDirection: "row",
            alignItems: "center",
            gap: SPACE_2,
            minWidth: 0,
          }}
        >
          <Icon markup={ICON_COMPASS} color={p().ink} size={20} />
          <Text style={{ fontSize: CONTROL, fontWeight: "500", color: p().ink }}>
            Genshin-Go
          </Text>
        </View>
        <View style={{ flex: 1, minWidth: 0 }} />
        <View
          testID="launcher-topbar-actions"
          style={{
            flexDirection: "row",
            alignItems: "center",
            gap: SPACE_1,
            flexShrink: 0,
          }}
        >
          <NotificationCenter snapshot={props.home} apply={props.applyHome} />
          <IconButton
            testID="launcher-theme-toggle"
            icon={dark() ? ICON_SUN : ICON_MOON}
            label={dark() ? "切换浅色模式" : "切换深色模式"}
            tooltip={dark() ? "切换浅色模式" : "切换深色模式"}
            onPress={props.onToggleTheme}
          />
        </View>
      </View>
    </TitleBar>
  );
}

function NavItem(props: {
  meta: (typeof MAIN_PAGES)[number];
  page: PageKey;
  collapsed: boolean;
  onNavigate: (page: PageKey) => void;
}) {
  return (
    <BaseButton
      testID={props.meta.testID}
      role="link"
      selected={props.page === props.meta.key}
      accessibilityLabel={props.meta.label}
      accessibilityState={{
        selected: props.page === props.meta.key,
        current: props.page === props.meta.key ? "page" : undefined,
      }}
      tooltip={
        <Tooltip
          delay={120}
          placement="right"
          disabled={!props.collapsed}
          style={{
            paddingHorizontal: SPACE_2,
            paddingVertical: SPACE_1,
            borderRadius: RADIUS_CONTROL,
            backgroundColor: p().tooltipBg,
          }}
        >
          <Text style={{ fontSize: META, color: p().tooltipInk }}>{props.meta.label}</Text>
        </Tooltip>
      }
      onPress={() => props.onNavigate(props.meta.key)}
      style={{
        width: "100%",
        minWidth: 0,
        height: NAV_ITEM_HEIGHT,
        flexDirection: "row",
        alignItems: "center",
        justifyContent: props.collapsed ? "center" : "flex-start",
        gap: SPACE_3,
        paddingHorizontal: props.collapsed ? SPACE_1 : SPACE_3,
        borderRadius: RADIUS_CONTROL,
        backgroundColor: props.page === props.meta.key ? p().navActiveBg : p().surface,
        transitionProperty: "background-color",
        transitionDuration: reduceMotion() ? 0 : 120,
      }}
      hoverStyle={{
        backgroundColor:
          props.page === props.meta.key ? p().navActiveBg : p().navHoverBg,
      }}
      activeStyle={{
        backgroundColor:
          props.page === props.meta.key ? p().navActiveBg : p().buttonPressBg,
      }}
      focusVisibleStyle={focusRing()}
    >
      <Icon
        markup={props.meta.icon}
        color={props.page === props.meta.key ? p().navActiveInk : p().mutedInk}
        size={20}
      />
      {!props.collapsed ? (
        <Text
          style={{
            fontSize: CONTROL,
            fontWeight: props.page === props.meta.key ? "500" : "400",
            color: props.page === props.meta.key ? p().navActiveInk : p().ink,
          }}
        >
          {props.meta.label}
        </Text>
      ) : null}
    </BaseButton>
  );
}

function AccountCard(props: {
  page: PageKey;
  collapsed: boolean;
  account: AccountSummary;
  onNavigate: (page: PageKey) => void;
}) {
  return (
    <BaseButton
      testID="nav-account"
      role="link"
      selected={props.page === "account"}
      accessibilityLabel="账号管理"
      accessibilityState={{
        selected: props.page === "account",
        current: props.page === "account" ? "page" : undefined,
      }}
      tooltip={
        <Tooltip
          delay={150}
          placement="right"
          style={{
            paddingHorizontal: SPACE_2,
            paddingVertical: SPACE_1,
            borderRadius: RADIUS_CONTROL,
            backgroundColor: p().tooltipBg,
          }}
        >
          <Text style={{ fontSize: META, color: p().tooltipInk }}>{props.account.subtitle}</Text>
        </Tooltip>
      }
      onPress={() => props.onNavigate("account")}
      style={{
        width: "100%",
        minWidth: 0,
        gap: SPACE_1,
        padding: props.collapsed ? SPACE_1 : SPACE_2,
        alignItems: props.collapsed ? "center" : "stretch",
        borderRadius: RADIUS_CONTROL,
        borderWidth: 1,
        borderColor: props.collapsed ? p().surface : p().border,
        backgroundColor:
          props.page === "account"
            ? p().navActiveBg
            : props.collapsed
              ? p().surface
              : p().card,
        height: props.collapsed ? NAV_ITEM_HEIGHT : undefined,
        justifyContent: props.collapsed ? "center" : "flex-start",
        transitionProperty: "background-color",
        transitionDuration: reduceMotion() ? 0 : 120,
      }}
      hoverStyle={{
        backgroundColor:
          props.page === "account" ? p().navActiveBg : p().navHoverBg,
      }}
      activeStyle={{
        backgroundColor:
          props.page === "account" ? p().navActiveBg : p().buttonPressBg,
      }}
      focusVisibleStyle={focusRing()}
    >
      {props.collapsed ? (
        <Avatar size={32} />
      ) : (
        <View style={{ gap: SPACE_1, minWidth: 0 }}>
          <View
            style={{
              flexDirection: "row",
              alignItems: "center",
              gap: SPACE_2,
              minWidth: 0,
            }}
          >
            <Avatar size={28} />
            <View style={{ flex: 1, minWidth: 0 }}>
              <Text
                style={{
                  fontSize: CONTROL,
                  fontWeight: "500",
                  color: props.page === "account" ? p().navActiveInk : p().ink,
                  numberOfLines: 1,
                  textOverflow: "ellipsis",
                }}
              >
                {props.account.title}
              </Text>
            </View>
            <Icon
              markup={ICON_CHEVRON_RIGHT}
              color={props.page === "account" ? p().navActiveInk : p().mutedInk}
              size={16}
            />
          </View>
          <View
            style={{
              flexDirection: "row",
              alignItems: "center",
              gap: SPACE_1,
              minWidth: 0,
            }}
          >
            <StatusDot tone={props.account.tone} size={6} />
            <Text
              style={{
                flexShrink: 0,
                fontSize: META,
                fontWeight: "500",
                color: props.page === "account" ? p().navActiveInk : p().ink,
              }}
            >
              {props.account.statusTitle}
            </Text>
            <Text
              style={{
                flexShrink: 0,
                fontSize: META,
                color: props.page === "account" ? p().navActiveInk : p().mutedInk,
              }}
            >
              ·
            </Text>
            <Text
              style={{
                flex: 1,
                minWidth: 0,
                fontSize: META,
                color: props.page === "account" ? p().navActiveInk : p().mutedInk,
                fontVariant: ["tabular-nums"],
                numberOfLines: 1,
                textOverflow: "ellipsis",
              }}
            >
              {props.account.subtitle}
            </Text>
          </View>
        </View>
      )}
    </BaseButton>
  );
}

function Sidebar(props: {
  page: PageKey;
  collapsed: boolean;
  account: AccountSummary;
  onNavigate: (page: PageKey) => void;
}) {
  const settings = PAGES.settings;
  return (
    <View
      testID="launcher-sidebar"
      role="navigation"
      accessibilityLabel="主导航"
      style={{
        width: props.collapsed ? SIDEBAR_COLLAPSED_WIDTH : SIDEBAR_EXPANDED_WIDTH,
        flexShrink: 0,
        minHeight: 0,
        padding: SPACE_2,
        gap: SPACE_1,
        backgroundColor: p().surface,
      }}
    >
      <Scroll
        testID="launcher-sidebar-nav"
        style={{ flex: 1, minHeight: 0 }}
        contentStyle={{ gap: SPACE_1 }}
      >
        {MAIN_PAGES.map((meta) => (
          <NavItem
            meta={meta}
            page={props.page}
            collapsed={props.collapsed}
            onNavigate={props.onNavigate}
          />
        ))}
      </Scroll>
      <View testID="launcher-sidebar-bottom" style={{ gap: SPACE_1, flexShrink: 0 }}>
        <View style={{ height: 1, backgroundColor: p().border }} />
        <AccountCard
          page={props.page}
          collapsed={props.collapsed}
          account={props.account}
          onNavigate={props.onNavigate}
        />
        <NavItem
          meta={settings}
          page={props.page}
          collapsed={props.collapsed}
          onNavigate={props.onNavigate}
        />
      </View>
    </View>
  );
}

/** Root TSX workbench shell. */
export function AppShell() {
  const page = signal<PageKey>("home");
  const collapsed = signal(false);
  const theme = signal<ThemeKey>("system");
  const account = signal<AccountSummary>({
    title: "未登录账号",
    subtitle: "添加账号",
    tone: "neutral",
    statusTitle: "未授权",
    statusSubtitle: "扫码授权",
  });
  const uid = signal<string | null>(null);
  const encyclopediaBrowse = createEncyclopediaBrowseState();
  const encyclopediaStack = signal<EncyclopediaRouteEntry[]>([]);
  const encyclopediaOrigin = signal<PageKey | null>(null);
  const profileIntent = signal<{ tab: "roster" | "growth"; nonce: number } | null>(null);
  let profileIntentSeq = 0;
  const runtimeReady = signal(true);
  const homeSnapshot = signal<HomeGameSnapshot>(
    NativeHomeGame.emptySnapshot() as HomeGameSnapshot,
  );
  let previousHomeSnapshot: HomeGameSnapshot | null = null;

  const navigate = (next: PageKey) => {
    if (page() !== next) {
      if (page() === "encyclopedia" || next === "encyclopedia") {
        encyclopediaOrigin.set(null);
      }
      page.set(next);
    }
  };

  const focusEncyclopediaTab = (category: LinkTarget["category"]) => {
    const nextTab = tabKeyForCategory(category);
    if (encyclopediaBrowse.tab() !== nextTab) {
      encyclopediaBrowse.tab.set(nextTab);
      encyclopediaBrowse.filters.set({});
      encyclopediaBrowse.page.set(0);
      encyclopediaBrowse.query.set("");
      encyclopediaBrowse.expandedGroups.set({});
    }
  };

  const openEncyclopediaTarget = (
    target: LinkTarget,
    options?: { origin?: PageKey; trailName?: string },
  ) => {
    const current = page();
    const entry = {
      target: { category: target.category, slug: target.slug },
      trailName: options?.trailName,
      state: createDetailState(),
    };
    if (current !== "encyclopedia") {
      focusEncyclopediaTab(target.category);
      encyclopediaOrigin.set(options?.origin ?? current);
      encyclopediaStack.set([entry]);
      encyclopediaBrowse.query.set("");
      encyclopediaBrowse.page.set(0);
      encyclopediaBrowse.expanded.set(false);
      page.set("encyclopedia");
      return;
    }
    encyclopediaStack.update((stack) => {
      const top = stack[stack.length - 1];
      if (
        top &&
        top.target.category === target.category &&
        top.target.slug === target.slug
      ) {
        return stack;
      }
      return [...stack, entry];
    });
  };

  const openEncyclopediaLink = (link: LinkRef) => {
    openEncyclopediaTarget(link, {
      trailName: link.trailName ?? link.name,
    });
  };

  const selectEncyclopediaCard = (link: LinkRef) => {
    const current = page();
    const entry = {
      target: { category: link.category, slug: link.slug },
      trailName: link.trailName ?? link.name,
      state: createDetailState(),
    };
    if (current !== "encyclopedia") {
      focusEncyclopediaTab(link.category);
      encyclopediaOrigin.set(current);
      page.set("encyclopedia");
    }
    encyclopediaStack.set([entry]);
  };

  const backEncyclopedia = () => {
    const stack = encyclopediaStack();
    if (stack.length > 1) {
      encyclopediaStack.set(stack.slice(0, -1));
      return;
    }
    if (stack.length === 1) {
      const origin = encyclopediaOrigin();
      encyclopediaStack.set([]);
      if (origin) {
        encyclopediaOrigin.set(null);
        page.set(origin);
      }
    }
  };

  const backToEncyclopediaIndex = (index: number) => {
    const stack = encyclopediaStack();
    if (index < 0) {
      if (stack.length > 1) {
        encyclopediaStack.set(stack.slice(0, 1));
        return;
      }
      const origin = encyclopediaOrigin();
      encyclopediaStack.set([]);
      if (origin) {
        encyclopediaOrigin.set(null);
        page.set(origin);
      }
      return;
    }
    if (index < stack.length) {
      encyclopediaStack.set(stack.slice(0, index + 1));
    }
  };

  const stayInEncyclopedia = () => {
    encyclopediaOrigin.set(null);
    encyclopediaStack.set([]);
  };

  const clearEncyclopediaSelection = () => {
    encyclopediaStack.set([]);
  };

  const openProfilePanel = (tab: "roster" | "growth") => {
    profileIntentSeq += 1;
    profileIntent.set({ tab, nonce: profileIntentSeq });
    navigate("profile");
  };

  const updateEncyclopediaState = (patch: Partial<DetailState>) => {
    encyclopediaStack.update((stack) => {
      if (stack.length === 0) return stack;
      const top = stack[stack.length - 1];
      return [
        ...stack.slice(0, -1),
        { ...top, state: { ...top.state, ...patch } },
      ];
    });
  };

  const encyclopediaNavigation: EncyclopediaNavigation = {
    openDetail: openEncyclopediaTarget,
  };
  registerEncyclopediaNavigation(encyclopediaNavigation);

  const applyAccount = (next: AccountSummary) => {
    account.set(next);
    const match = /^UID\s+(\d+)$/.exec(next.subtitle);
    uid.set(match ? match[1] : null);
  };

  const applySettings = (next: SettingsSnapshot) => {
    const nextTheme: ThemeKey =
      next.general.theme === "light" || next.general.theme === "dark"
        ? next.general.theme
        : "system";
    if (theme() !== nextTheme) {
      theme.set(nextTheme);
      setColorScheme(nextTheme);
    }
    if (collapsed() !== next.general.sidebarCollapsed) {
      collapsed.set(next.general.sidebarCollapsed);
    }
  };

  effect(() => {
    let active = true;
    let homeToken: number | null = null;
    let homeDelivered = false;
    const applyHomeSnapshot = (next: HomeGameSnapshot) => {
      observeHomeGameSnapshot(previousHomeSnapshot, next);
      previousHomeSnapshot = next;
      homeSnapshot.set(next);
    };
    NativeHomeGame.subscribe((next: HomeGameSnapshot) => {
      homeDelivered = true;
      if (active) applyHomeSnapshot(next);
    })
      .then((subscription: HomeGameSubscription) => {
        if (!active) {
          NativeHomeGame.unsubscribe(subscription.token);
          return;
        }
        homeToken = subscription.token;
        if (!homeDelivered) applyHomeSnapshot(subscription.snapshot);
      })
      .catch(() => {});
    return () => {
      active = false;
      if (homeToken !== null) {
        const token = homeToken;
        homeToken = null;
        NativeHomeGame.unsubscribe(token);
      }
    };
  });

  const applyHomeGame = (action: Promise<HomeGameSnapshot>) => {
    action
      .then((next) => {
        homeSnapshot.set(next);
      })
      .catch(() => {});
  };

  effect(() => {
    let active = true;
    let settingsToken: number | null = null;
    let accountToken: number | null = null;
    let settingsDelivered = false;
    let accountDelivered = false;
    const applyAccountSnapshot = (next: AccountSnapshot) => {
      const sidebar = next.sidebar;
      applyAccount({
        title: sidebar.title,
        subtitle: sidebar.subtitle,
        tone: asTone(sidebar.tone),
        statusTitle: sidebar.statusTitle,
        statusSubtitle: sidebar.statusSubtitle,
      });
    };
    NativeSettings.subscribe((next: SettingsSnapshot) => {
      settingsDelivered = true;
      if (active) applySettings(next);
    })
      .then((subscription) => {
        if (!active) {
          NativeSettings.unsubscribe(subscription.token);
          return;
        }
        settingsToken = subscription.token;
        if (!settingsDelivered) applySettings(subscription.snapshot);
      })
      .catch(() => {});
    NativeAccount.subscribe((next: AccountSnapshot) => {
      accountDelivered = true;
      if (active) applyAccountSnapshot(next);
    })
      .then((subscription) => {
        if (!active) {
          NativeAccount.unsubscribe(subscription.token);
          return;
        }
        accountToken = subscription.token;
        if (!accountDelivered) applyAccountSnapshot(subscription.snapshot);
      })
      .catch(() => {});
    return () => {
      active = false;
      if (settingsToken !== null) {
        const token = settingsToken;
        settingsToken = null;
        NativeSettings.unsubscribe(token);
      }
      if (accountToken !== null) {
        const token = accountToken;
        accountToken = null;
        NativeAccount.unsubscribe(token);
      }
    };
  });

  const toggleSidebar = () => {
    const next = !collapsed();
    collapsed.set(next);
    NativeSettings.setSidebarCollapsed(next)
      .then((snapshot: SettingsSnapshot) => applySettings(snapshot))
      .catch(() => {});
  };

  const toggleTheme = () => {
    const next: ThemeKey = colorScheme() === "dark" ? "light" : "dark";
    theme.set(next);
    setColorScheme(next);
    NativeSettings.setTheme(next)
      .then((snapshot: SettingsSnapshot) => applySettings(snapshot))
      .catch(() => {});
  };

  return (
    <UidContext.Provider value={uid}>
      <EncyclopediaNavigationContext.Provider value={encyclopediaNavigation}>
      <View
        testID="launcher-root"
        style={{
          flex: 1,
          minHeight: 0,
          minWidth: 0,
          backgroundColor: p().paper,
        }}
      >
        <TopBar
          collapsed={collapsed()}
          theme={theme()}
          home={homeSnapshot}
          applyHome={applyHomeGame}
          onToggleSidebar={toggleSidebar}
          onToggleTheme={toggleTheme}
        />
        <View style={{ height: 1, flexShrink: 0, backgroundColor: p().border }} />
        <View style={{ flex: 1, minHeight: 0, flexDirection: "row" }}>
          <Sidebar
            page={page()}
            collapsed={collapsed()}
            account={account()}
            onNavigate={navigate}
          />
          <View style={{ width: 1, flexShrink: 0, backgroundColor: p().border }} />
          <View
            testID="launcher-content-area"
            role="region"
            accessibilityLabel="主内容"
            style={{
              flex: 1,
              minHeight: 0,
              minWidth: 0,
              backgroundColor: p().paper,
            }}
          >
            <GlobalNotificationBar />
            <View style={{ flex: 1, minHeight: 0, minWidth: 0, position: "relative" }}>
              <View
                style={{
                  flex: 1,
                  minHeight: 0,
                  minWidth: 0,
                  display: page() === "inventory" ? "flex" : "none",
                }}
              >
                <InventoryPage
                  active={() => page() === "inventory"}
                  uid={() => uid()}
                  onOpenAccount={() => navigate("account")}
                />
              </View>
              <View
                style={{
                  flex: 1,
                  minHeight: 0,
                  minWidth: 0,
                  display: page() === "achievements" ? "flex" : "none",
                }}
              >
                <AchievementsPage
                  active={() => page() === "achievements"}
                  uid={() => uid()}
                  onOpenAccount={() => navigate("account")}
                  onOpenCapture={() => navigate("home")}
                />
              </View>
              <If when={page() === "encyclopedia"}>
                <EncyclopediaPage
                  active={() => page() === "encyclopedia"}
                  browse={encyclopediaBrowse}
                  stack={() => encyclopediaStack()}
                  origin={() => encyclopediaOrigin()}
                  uid={() => uid()}
                  onBack={backEncyclopedia}
                  onBackTo={backToEncyclopediaIndex}
                  onStayInLibrary={stayInEncyclopedia}
                  onClearSelection={clearEncyclopediaSelection}
                  onSelectCard={selectEncyclopediaCard}
                  onOpenDetail={openEncyclopediaLink}
                  onUpdateState={updateEncyclopediaState}
                  onOpenPanel={openProfilePanel}
                />
              </If>
              <View
                style={{
                  flex: 1,
                  minHeight: 0,
                  minWidth: 0,
                  display: page() === "settings" ? "flex" : "none",
                }}
              >
                <SettingsPage collapsed={collapsed()} />
              </View>
              <If when={page() === "account"}>
                <AccountPage collapsed={collapsed()} onNavigate={navigate} />
              </If>
              <View
                testID="launcher-home-host"
                style={{
                  flex: 1,
                  minHeight: 0,
                  minWidth: 0,
                  display: page() === "home" ? "flex" : "none",
                }}
              >
                <HomePage
                  active={() => runtimeReady() && page() === "home"}
                  collapsed={collapsed()}
                  onNavigate={navigate}
                />
              </View>
              <View
                testID="launcher-game-host"
                style={{
                  flex: 1,
                  minHeight: 0,
                  minWidth: 0,
                  display: page() === "game" ? "flex" : "none",
                }}
              >
                <GamePage
                  active={() => runtimeReady() && page() === "game"}
                  collapsed={collapsed()}
                />
              </View>
              <View
                testID="launcher-wishes-host"
                style={{
                  flex: 1,
                  minHeight: 0,
                  minWidth: 0,
                  display: page() === "wishes" ? "flex" : "none",
                }}
              >
                <WishesPage
                  collapsed={collapsed()}
                  active={() => page() === "wishes"}
                  onNavigate={navigate}
                />
              </View>
              <View
                testID="launcher-plugins-host"
                style={{
                  flex: 1,
                  minHeight: 0,
                  minWidth: 0,
                  display: page() === "plugins" ? "flex" : "none",
                }}
              >
                <PluginsPage
                  active={() =>
                    runtimeReady() && (page() === "plugins" || page() === "home")
                  }
                  collapsed={collapsed()}
                />
              </View>
              <View
                testID="launcher-profile-host"
                style={{
                  flex: 1,
                  minHeight: 0,
                  minWidth: 0,
                  display: page() === "profile" ? "flex" : "none",
                }}
              >
                <ProfilePage
                  collapsed={collapsed()}
                  onNavigate={navigate}
                  active={() => page() === "profile"}
                  intent={() => profileIntent()}
                  onIntentConsumed={() => profileIntent.set(null)}
                />
              </View>
            </View>
          </View>
        </View>
        <ToastStack />
      </View>
      </EncyclopediaNavigationContext.Provider>
    </UidContext.Provider>
  );
}
