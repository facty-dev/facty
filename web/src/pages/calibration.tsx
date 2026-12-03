import { Crosshair } from "lucide-react"
import { NotYet } from "@/pages/not-yet"

export default function CalibrationPage() {
  return (
    <NotYet
      title="Calibration"
      blurb="Which rung caught which planted defect — the report a gate is trusted only after it has been shown to fail."
      icon={Crosshair}
      slice="slice 2 — mutation calibration (T2.4)"
    />
  )
}
