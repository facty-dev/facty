import { Network } from "lucide-react"
import { NotYet } from "@/pages/not-yet"

export default function TreePage() {
  return (
    <NotYet
      title="Strategy"
      blurb="Goals worth reaching, the solutions chosen for them, and the experiments that test them. Every piece of work ties back to a goal."
      icon={Network}
      coming="the goal tree"
    />
  )
}
