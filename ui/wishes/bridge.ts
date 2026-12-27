//! Thin typed wrapper around the Rust `NativeWishes` module.

import { NativeWishes } from "genshin-go/native";
import type {
  BridgeNotice,
  ClearWishesOutcome,
  DetailRequest,
  DetailResponse,
  ExportOutcome,
  ImportOutcome,
  PendingSelection,
  PickFileResponse,
  PoolOrderOutcome,
  SwitchUidOutcome,
  WishesSnapshot,
  WishesSubscription,
  WishSyncOutcome,
} from "./types";

export function subscribeWishes(
  listener: (snapshot: WishesSnapshot) => void,
): Promise<WishesSubscription> {
  return NativeWishes.subscribe((value: unknown) => {
    listener(value as WishesSnapshot);
  }) as Promise<WishesSubscription>;
}

export function unsubscribeWishes(token: number): void {
  NativeWishes.unsubscribe(token);
}

export function getWishesSnapshot(): Promise<WishesSnapshot> {
  return NativeWishes.getSnapshot() as Promise<WishesSnapshot>;
}

export function detailWishes(request: DetailRequest): DetailResponse {
  return NativeWishes.detail(request) as DetailResponse;
}

export function loadWishIcon(category: string, slug: string): Promise<string | null> {
  return NativeWishes.icon(category, slug) as Promise<string | null>;
}

export function pickImportFile(): Promise<PickFileResponse> {
  return NativeWishes.pickImportFile() as Promise<PickFileResponse>;
}

export function startImport(path: string): Promise<ImportOutcome> {
  return NativeWishes.startImport(path) as Promise<ImportOutcome>;
}

export function selectImportGroup(index: number): Promise<PendingSelection> {
  return NativeWishes.selectImportGroup(index) as Promise<PendingSelection>;
}

export function selectImportTarget(uid: string): Promise<PendingSelection> {
  return NativeWishes.selectImportTarget(uid) as Promise<PendingSelection>;
}

export function confirmImport(): Promise<ImportOutcome> {
  return NativeWishes.confirmImport() as Promise<ImportOutcome>;
}

export function cancelImport(): Promise<ImportOutcome> {
  return NativeWishes.cancelImport() as Promise<ImportOutcome>;
}

export function clearImport(): void {
  NativeWishes.clearImport();
}

export function exportDefault(): Promise<{ notice: BridgeNotice | null }> {
  return NativeWishes.exportDefault() as Promise<{ notice: BridgeNotice | null }>;
}

export function exportWithPicker(): Promise<ExportOutcome> {
  return NativeWishes.exportWithPicker() as Promise<ExportOutcome>;
}

export function openUigfStandard(): Promise<boolean> {
  return NativeWishes.openStandard() as Promise<boolean>;
}

export function startWishSync(): Promise<WishSyncOutcome> {
  return NativeWishes.startSync() as Promise<WishSyncOutcome>;
}

export function cancelWishSync(): Promise<{ ok: boolean }> {
  return NativeWishes.cancelSync() as Promise<{ ok: boolean }>;
}

export function setWishesPoolOrder(order: string[]): Promise<PoolOrderOutcome> {
  return NativeWishes.setPoolOrder(order) as Promise<PoolOrderOutcome>;
}

export function clearWishes(): Promise<ClearWishesOutcome> {
  return NativeWishes.clearWishes() as Promise<ClearWishesOutcome>;
}

export function switchWishesUid(uid: string): Promise<SwitchUidOutcome> {
  return NativeWishes.switchUid(uid) as Promise<SwitchUidOutcome>;
}
