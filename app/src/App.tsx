import { Dashboard } from "./components/Dashboard";
import { Flyout } from "./components/Flyout";
import { useHub } from "./hub";

export function App() {
  const { mode, demo, toast } = useHub();
  return (
    <div className="shell" data-mode={mode} data-host={demo ? "browser" : "tauri"}>
      {mode === "dashboard" ? <Dashboard /> : <Flyout />}
      {toast && (
        <div key={toast.id} className="toast" data-tone={toast.tone} role="status">
          {toast.text}
        </div>
      )}
    </div>
  );
}
