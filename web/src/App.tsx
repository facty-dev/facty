import { Route, Routes } from "react-router-dom"
import { AppShell } from "@/components/layout/app-shell"
import FloorPage from "@/pages/floor"
import CaseDetailPage from "@/pages/case-detail"
import NeedsYouPage from "@/pages/needs-you"
import TreePage from "@/pages/tree"
import CalibrationPage from "@/pages/calibration"
import SettingsPage from "@/pages/settings"

export default function App() {
  return (
    <Routes>
      <Route element={<AppShell />}>
        <Route index element={<FloorPage />} />
        <Route path="cases/:caseId" element={<CaseDetailPage />} />
        <Route path="needs-you" element={<NeedsYouPage />} />
        <Route path="tree" element={<TreePage />} />
        <Route path="calibration" element={<CalibrationPage />} />
        <Route path="settings" element={<SettingsPage />} />
      </Route>
    </Routes>
  )
}
