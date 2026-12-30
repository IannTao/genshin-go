//! Shared singleton stores for every native reactive bridge.
//!
//! The shell and pages retain the same store so one Rust listener feeds all
//! consumers (no double subscription / serialization). Hidden page-only
//! stores release the listener until the page becomes active again.

import {
  NativeAccount,
  NativeHomeGame,
  NativePlugins,
  NativeSettings,
  type AccountSnapshot,
  type AccountSubscription,
  type HomeGameSnapshot,
  type HomeGameSubscription,
  type PluginsSnapshot,
  type PluginsSubscription,
  type SettingsSnapshot,
  type SettingsSubscription,
} from "genshin-go/native";
import { emptyProfileSnapshot, type ProfileSnapshot } from "../profile/types";
import { subscribeProfile, unsubscribeProfile } from "../profile/bridge";
import { subscribeWishes, unsubscribeWishes } from "../wishes/bridge";
import type { WishesSnapshot } from "../wishes/types";
import {
  createNativeStore,
  type NativeStore,
  type NativeSubscriptionAdapter,
} from "./native-store";

const accountAdapter: NativeSubscriptionAdapter<AccountSnapshot, AccountSubscription> = {
  subscribe: (listener) => NativeAccount.subscribe(listener) as Promise<AccountSubscription>,
  unsubscribe: (token) => {
    NativeAccount.unsubscribe(token);
  },
};

const settingsAdapter: NativeSubscriptionAdapter<SettingsSnapshot, SettingsSubscription> = {
  subscribe: (listener) =>
    NativeSettings.subscribe(listener) as Promise<SettingsSubscription>,
  unsubscribe: (token) => {
    NativeSettings.unsubscribe(token);
  },
};

const homeGameAdapter: NativeSubscriptionAdapter<HomeGameSnapshot, HomeGameSubscription> = {
  subscribe: (listener) =>
    NativeHomeGame.subscribe(listener) as Promise<HomeGameSubscription>,
  unsubscribe: (token) => {
    NativeHomeGame.unsubscribe(token);
  },
};

const pluginsAdapter: NativeSubscriptionAdapter<PluginsSnapshot, PluginsSubscription> = {
  subscribe: (listener) => NativePlugins.subscribe(listener),
  unsubscribe: (token) => {
    NativePlugins.unsubscribe(token);
  },
};

const wishesAdapter: NativeSubscriptionAdapter<WishesSnapshot> = {
  subscribe: (listener) => subscribeWishes(listener),
  unsubscribe: (token) => {
    unsubscribeWishes(token);
  },
};

const profileAdapter: NativeSubscriptionAdapter<ProfileSnapshot> = {
  subscribe: (listener) => subscribeProfile(listener),
  unsubscribe: (token) => {
    unsubscribeProfile(token);
  },
};

/** Home/Game snapshot shared by the shell notifications and both pages. */
export const homeGameStore = createNativeStore<HomeGameSnapshot>({
  adapter: homeGameAdapter,
  initial: null,
});

/** Settings snapshot shared by the shell theme/sidebar and SettingsPage. */
export const settingsStore = createNativeStore<SettingsSnapshot>({
  adapter: settingsAdapter,
  initial: null,
  readRevision: (snapshot) => snapshot.revision,
});

/** Account snapshot shared by the shell sidebar and AccountPage. */
export const accountStore = createNativeStore<AccountSnapshot>({
  adapter: accountAdapter,
  initial: null,
});

/** Plugins snapshot owned by the Plugins page while visible. */
export const pluginsStore = createNativeStore<PluginsSnapshot>({
  adapter: pluginsAdapter,
  initial: null,
  readRevision: (snapshot) => snapshot.revision,
});

/** Wishes snapshot owned by the Wishes page while visible. */
export const wishesStore = createNativeStore<WishesSnapshot>({
  adapter: wishesAdapter,
  initial: null,
  readRevision: (snapshot) => snapshot.revision,
});

/** Profile snapshot owned by the Profile page while visible. */
export const profileStore: NativeStore<ProfileSnapshot> = createNativeStore<ProfileSnapshot>({
  adapter: profileAdapter,
  initial: emptyProfileSnapshot(),
});

/** Resets every shared store when a new shell session mounts. */
export function resetNativeStores(): void {
  homeGameStore.reset();
  settingsStore.reset();
  accountStore.reset();
  pluginsStore.reset();
  wishesStore.reset();
  profileStore.reset();
}
