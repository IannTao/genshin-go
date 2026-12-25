import { AlertBanner } from "./AlertBanner";
import { noticeTone } from "./internal";

/** Structural notice shape shared by native bridge notice projections. */
export interface NoticeValue {
  tone: string;
  message: string;
}

/**
 * Renders a bridge `{ tone, message }` notice through the shared AlertBanner.
 * Returns nothing while the notice is absent.
 */
export function NoticeBanner(props: {
  notice: NoticeValue | null | undefined;
  testID?: string;
}) {
  return (
    <If when={props.notice}>
      {(notice) => (
        <AlertBanner
          testID={props.testID}
          tone={noticeTone(notice().tone)}
          message={notice().message}
        />
      )}
    </If>
  );
}
