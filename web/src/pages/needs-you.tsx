import { BellDot } from "lucide-react"
import { NotYet } from "@/pages/not-yet"

export default function NeedsYouPage() {
  return (
    <NotYet
      title="Waiting on you"
      blurb="Questions the factory cannot answer for itself. It waits here rather than guessing."
      icon={BellDot}
      coming="live decisions"
    />
  )
}
