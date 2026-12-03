import { BellDot } from "lucide-react"
import { NotYet } from "@/pages/not-yet"

export default function NeedsYouPage() {
  return (
    <NotYet
      title="Needs you"
      blurb="Decisions the factory parks for a human — an unattended gate without a default stops here; it never guesses."
      icon={BellDot}
      slice="slice 1 — run states (T1.2), queue UI in slice 3 (T3.3)"
    />
  )
}
