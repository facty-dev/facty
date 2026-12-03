/** The ops registry client — the only API the floor speaks (ADR-0020: the UI
 * is a client of the gateway; it never sees a store). Same origin as the
 * gateway that serves this SPA, so no base URL is configured. */

export interface OpsRegistry {
  post: string[]
  get: string[]
}

export interface BundleEntry {
  id: string
  version: string
  signed: boolean
  fingerprint: string
  title?: string
  statement?: string
  output?: string
}

export interface CaseEntry {
  id: string
  [key: string]: unknown
}

async function getJson<T>(path: string): Promise<T> {
  const res = await fetch(path, { headers: { Accept: "application/json" } })
  const body = await res.json().catch(() => null)
  if (!res.ok) {
    const reason = (body && typeof body.error === "string") ? body.error : `HTTP ${res.status}`
    throw new Error(reason)
  }
  return body as T
}

export const fetchOps = () => getJson<OpsRegistry>("/api/ops")
export const fetchCases = () =>
  getJson<{ cases: CaseEntry[] }>("/api/cases").then((r) => r.cases ?? [])
export const fetchBundles = () =>
  getJson<{ bundles: BundleEntry[] }>("/api/bundles").then((r) => r.bundles ?? [])
