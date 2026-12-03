import { expect, test } from "@playwright/test"

// J1 — the supervisor opens the dashboard.
// The first journey of the regression suite: the shell renders, it reads
// the gateway's real operation registry, every route renders its screen
// with plain-language names (rule 10), and the dashboard never invents
// state it cannot prove.
test.describe("J1 — the supervisor opens the dashboard", () => {
  test("the shell renders with the server's live operation count", async ({ page }) => {
    await page.goto("/")
    // the brand and motto live in the sidebar; the header carries the status
    await expect(page.getByText("Facty", { exact: true })).toBeVisible()
    await expect(page.getByText("Good Old Fashioned AI Software Factory")).toBeVisible()
    // the status pill reads the real registry (store-free, so it works even
    // when the case store is down)
    await expect(page.getByTestId("api-status")).toContainText(/API online · \d+ operations/)
    // the cases card renders — the case list, or the store's own reason
    await expect(page.getByTestId("floor-cases")).toBeVisible()
  })

  test("every screen renders with its plain name", async ({ page }) => {
    const routes: Array<[string, RegExp]> = [
      ["/", /^Overview$/],
      ["/needs-you", /^Waiting on you$/],
      ["/tree", /^Strategy$/],
      ["/calibration", /^Reliability$/],
      ["/settings", /^Settings$/],
    ]
    for (const [path, heading] of routes) {
      await page.goto(path)
      await expect(page.getByRole("heading", { level: 1 })).toHaveText(heading)
    }
  })

  test("a case deep link renders the case screen", async ({ page }) => {
    await page.goto("/cases/demo-case")
    await expect(page.getByRole("heading", { level: 1 })).toContainText("demo-case")
  })
})
