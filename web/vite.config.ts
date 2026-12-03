import { fileURLToPath, URL } from "node:url"
import { defineConfig } from "vite"
import react from "@vitejs/plugin-react"
import tailwindcss from "@tailwindcss/vite"

// base "/" — the gateway serves the SPA at the root, and absolute asset URLs
// survive deep links (a relative base resolves `./assets/…` under the route
// path, e.g. /cases/assets/…, which 404s into the HTML fallback). ADR-0022
// records the amendment to ADR-0011's relative-base caution.
export default defineConfig({
  plugins: [react(), tailwindcss()],
  resolve: {
    alias: { "@": fileURLToPath(new URL("./src", import.meta.url)) },
  },
})
