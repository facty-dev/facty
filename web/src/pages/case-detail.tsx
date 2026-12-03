import { useParams } from "react-router-dom"
import { FileSearch } from "lucide-react"
import { NotYet } from "@/pages/not-yet"

export default function CaseDetailPage() {
  const { caseId } = useParams()
  return (
    <NotYet
      title={caseId ? `Case ${caseId}` : "Case"}
      blurb="The run timeline, per-turn modes, verdicts and the derivation trace for this case."
      icon={FileSearch}
      slice="slice 1 — the orchestration substrate (T1.2–T1.4)"
    />
  )
}
