// TSX application root with the shell gated on the native runtime handshake.
import { View, signal } from "nsh";
import { Application, Window } from "nsh/desktop";
import { BridgeHost, NativeSettings } from "genshin-go/native";
import { AppShell } from "./shell/AppShell";

function ShellGate(props: { ready: () => boolean }) {
  return (
    <If when={props.ready()}>
      {() => <AppShell />}
    </If>
  );
}

function RootApp() {
  const ready = signal(false);
  // The JS `<Window>` asks the native bridge for the close action and performs
  // it with desktop calls (introduced for NSH 0.10.1, kept through 0.12.0).
  const closeMainWindow = () => {
    const win = Window.get("main");
    if (!win) return;
    switch (NativeSettings.closeAction()) {
      case "tray":
        win.hide();
        break;
      case "quit":
        Application.quit();
        break;
      default:
        win.close();
        break;
    }
  };
  return (
    <Window id="main" closeOnPress={false} onClosePress={closeMainWindow}>
      <View style={{ flex: 1, minHeight: 0, minWidth: 0 }}>
        <BridgeHost onReady={() => ready.set(true)} />
        <ShellGate ready={() => ready()} />
      </View>
    </Window>
  );
}

export function App() {
  return <RootApp />;
}
