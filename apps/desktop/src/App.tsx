import { useEffect } from 'react';
import { HashRouter, Route, Routes } from 'react-router-dom';
import { Shell } from './components/layout/Shell';
import { About } from './pages/About';
import { CustomClean } from './pages/CustomClean';
import { Duplicates } from './pages/Duplicates';
import { Startup } from './pages/Startup';
import { DriverUpdater } from './pages/DriverUpdater';
import { Optimizer } from './pages/Optimizer';
import { SoftwareUpdater } from './pages/SoftwareUpdater';
import { SpeedUpPage } from './pages/SpeedUp';
import { Uninstaller } from './pages/Uninstaller';
import { Dashboard } from './pages/Dashboard';
import { Exclusions } from './pages/Exclusions';
import { HealthCheck } from './pages/HealthCheck';
import { HistoryPage } from './pages/History';
import { QuickClean } from './pages/QuickClean';
import { SettingsPage } from './pages/Settings';
import { applyAppearance, useSettings } from './store/settings';

export function App() {
  const load = useSettings((s) => s.load);
  const loaded = useSettings((s) => s.loaded);

  useEffect(() => {
    void load();
  }, [load]);

  // Follow the OS theme while the setting is "system".
  useEffect(() => {
    const mq = window.matchMedia('(prefers-color-scheme: dark)');
    const onChange = () => applyAppearance(useSettings.getState().settings);
    mq.addEventListener('change', onChange);
    return () => mq.removeEventListener('change', onChange);
  }, []);

  if (!loaded) return null;

  return (
    <HashRouter>
      <Shell>
        <Routes>
          <Route path="/" element={<Dashboard />} />
          <Route path="/health" element={<HealthCheck />} />
          <Route path="/duplicates" element={<Duplicates />} />
          <Route path="/startup" element={<Startup />} />
          <Route path="/uninstaller" element={<Uninstaller />} />
          <Route path="/speed-up" element={<SpeedUpPage />} />
          <Route path="/optimizer" element={<Optimizer />} />
          <Route path="/software-updater" element={<SoftwareUpdater />} />
          <Route path="/driver-updater" element={<DriverUpdater />} />
          <Route path="/custom-clean" element={<CustomClean />} />
          <Route path="/quick-clean" element={<QuickClean />} />
          <Route path="/history" element={<HistoryPage />} />
          <Route path="/exclusions" element={<Exclusions />} />
          <Route path="/settings" element={<SettingsPage />} />
          <Route path="/about" element={<About />} />
          <Route path="*" element={<Dashboard />} />
        </Routes>
      </Shell>
    </HashRouter>
  );
}
