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

// J2 — the first-time user gets a friendly start.
// An empty factory shows how to begin (the pack picker with a copyable
// start command), never a dead end. The suite runs against a fresh store,
// so this journey is the real first-run experience (rule 9: no invented
// state; rule 10: plain names).
test.describe("J2 — the first-time user gets a friendly start", () => {
  test("an empty factory shows how to start, not a dead end", async ({ page }) => {
    await page.goto("/")
    await expect(page.getByText("Start your first case")).toBeVisible()
    await expect(page.getByText("Cases can't load yet")).toHaveCount(0)
    const packs = page.getByTestId("pack-row")
    await expect(packs.first()).toBeVisible()
    expect(await packs.count()).toBeGreaterThan(0)
  })

  test("picking a pack gives a copyable start command", async ({ page }) => {
    await page.goto("/")
    const first = page.getByTestId("pack-row").first()
    await first.getByRole("button", { name: /copy/i }).click()
    await expect(first).toContainText("Copied")
    await expect(first).toContainText(/facty case init/)
  })
})
