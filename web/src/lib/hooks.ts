import { useQuery } from "@tanstack/react-query"
import { fetchBundles, fetchCases, fetchOps } from "@/lib/api"

/** The gateway's op registry — store-free, so it doubles as the API health
 * check. */
export function useOps() {
  return useQuery({
    queryKey: ["ops"],
    queryFn: fetchOps,
    // the registry only changes with a deploy; the pill reads it once a session
    staleTime: Infinity,
    retry: 1,
  })
}

export function useCases() {
  return useQuery({ queryKey: ["cases"], queryFn: fetchCases, retry: 0 })
}

export function useBundles() {
  return useQuery({ queryKey: ["bundles"], queryFn: fetchBundles, retry: 1 })
}
