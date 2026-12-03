import { expect, test } from "@playwright/test"

// J1 — the supervisor opens the floor.
// The first journey of the regression suite: the shell renders, it reads
// the gateway's real op registry, every route renders its screen, and the
// floor never invents state it cannot prove (rule 9).
test.describe("J1 — the supervisor opens the floor", () => {
  test("the shell renders with the gateway's live op registry", async ({ page }) => {
    await page.goto("/")
    // the brand and motto live in the sidebar; the banner carries the status
    await expect(page.getByText("Facty", { exact: true })).toBeVisible()
    await expect(page.getByText("Good Old Fashioned AI Software Factory")).toBeVisible()
    // the status pill reads the real registry (store-free, so it works even
    // when the case store is down)
    await expect(page.getByTestId("api-status")).toContainText(/\d+ read \/ \d+ write ops/)
    // the cases card renders — the case list, or the store's own reason
    await expect(page.getByTestId("floor-cases")).toBeVisible()
  })

  test("every floor route renders its screen", async ({ page }) => {
    const routes: Array<[string, RegExp]> = [
      ["/", /^Floor$/],
      ["/needs-you", /^Needs you$/],
      ["/tree", /^Strategy$/],
      ["/calibration", /^Calibration$/],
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
