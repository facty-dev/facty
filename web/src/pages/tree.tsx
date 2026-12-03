import { Network } from "lucide-react"
import { NotYet } from "@/pages/not-yet"

export default function TreePage() {
  return (
    <NotYet
      title="Strategy"
      blurb="The living opportunity tree: opportunities, solutions, experiments — every run traces to the opportunity it serves."
      icon={Network}
      slice="slice 4 — the strategic layer (T4.1–T4.2)"
    />
  )
}
