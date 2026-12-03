import { useCallback, useEffect, useState } from "react"

const KEY = "facty-theme"

function apply(theme: "dark" | "light") {
  document.documentElement.classList.toggle("dark", theme === "dark")
}

export function useTheme() {
  const [theme, setTheme] = useState<"dark" | "light">(() => {
    const stored = localStorage.getItem(KEY)
    return stored === "light" ? "light" : "dark"
  })

  useEffect(() => apply(theme), [theme])

  const toggle = useCallback(
    () => setTheme((t) => (t === "dark" ? "light" : "dark")),
    [],
  )

  return { theme, toggle }
}
