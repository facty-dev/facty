import { useParams } from "react-router-dom"
import { FileSearch } from "lucide-react"
import { NotYet } from "@/pages/not-yet"

export default function CaseDetailPage() {
  const { caseId } = useParams()
  return (
    <NotYet
      title={caseId ? `Case ${caseId}` : "Case"}
      blurb="The full story of this case — what the agent did, what the checks found, and the verdict with its reasoning."
      icon={FileSearch}
      coming="live case detail"
    />
  )
}
