import { Settings2 } from "lucide-react"
import { NotYet } from "@/pages/not-yet"

export default function SettingsPage() {
  return (
    <NotYet
      title="Settings"
      blurb="The agents working here, the models they run on, and how new work comes in."
      icon={Settings2}
      coming="agent and model settings"
    />
  )
}
