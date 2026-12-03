import { Settings2 } from "lucide-react"
import { NotYet } from "@/pages/not-yet"

export default function SettingsPage() {
  return (
    <NotYet
      title="Settings"
      blurb="Agents (harness, model, capability), signed pipeline configs, adoption and trust intake."
      icon={Settings2}
      slice="slice 1 — the agents registry (T1.2); pipeline pinning in slice 6 (T6.3)"
    />
  )
}
