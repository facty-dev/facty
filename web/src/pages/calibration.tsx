import { Crosshair } from "lucide-react"
import { NotYet } from "@/pages/not-yet"

export default function ReliabilityPage() {
  return (
    <NotYet
      title="Reliability"
      blurb="Proof the checks catch real problems: broken code planted on purpose, and which check caught it."
      icon={Crosshair}
      coming="the reliability report"
    />
  )
}
