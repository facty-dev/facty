import { test, expect } from '@playwright/test';

// The read-only screens: each answers one question, in words, from the
// artifacts the engine committed. Nothing here writes.

test('the review queue shows the verdict each case reached', async ({ page }) => {
  await page.goto('/');
  const main = page.locator('main');
  await expect(main).toContainText('Reviews');
  await expect(main).toContainText('The verdict each case reached, as the gate decided it.');
  await expect(main).toContainText('01-clean-feature');
  await expect(main).toContainText('ready');
  await expect(main).toContainText('02-hollow-test');
  await expect(main).toContainText('hollow-test');
});

test('one review reads as the ten sections the judgment document has', async ({ page }) => {
  await page.goto('/reviews/02-hollow-test');
  const main = page.locator('main');
  await expect(main).toContainText('02-hollow-test');
  await expect(main).toContainText('Verdict: blocked');
  for (const heading of ['1 Summary', '7 The verdict', '8 What follows', '10 The trace']) {
    await expect(main).toContainText(heading);
  }
});

test('the inbox says what is waiting, or that nothing is', async ({ page }) => {
  await page.goto('/inbox');
  const main = page.locator('main');
  await expect(main).toContainText('Inbox');
  await expect(main).toContainText('What the gate could not read, and put to a person.');
  // Either a queue of questions or the sentence that says there is none.
  await expect(main).toContainText(/Nothing is waiting|status/);
});

test('the ontology screen shows the document the gate judges with', async ({ page }) => {
  await page.goto('/ontology');
  const main = page.locator('main');
  await expect(main).toContainText('Ontology');
  await expect(main).toContainText('Repository:');
  await expect(main).toContainText('source');
  await expect(main).toContainText('tests');
});

test('the policy screen says what a finding obliges', async ({ page }) => {
  await page.goto('/policy');
  const main = page.locator('main');
  await expect(main).toContainText('Policy');
  await expect(main).toContainText('what a finding obliges');
  await expect(main).toContainText('withhold');
});

test('the packs screen lists every signed pack, verified', async ({ page }) => {
  await page.goto('/packs');
  const main = page.locator('main');
  await expect(main).toContainText('Packs');
  await expect(main).toContainText('attribution-silver-blaze');
  await expect(main).toContainText('yes');
});

test('the tree interview says every slot is answered on a stated tree', async ({ page }) => {
  await page.goto('/strategy/interview');
  const main = page.locator('main');
  await expect(main).toContainText('Tree interview');
  await expect(main).toContainText('Every slot the tree needs is answered');
  await expect(main).toContainText('goal.statement');
});

test('every door in the rail opens a page', async ({ page }) => {
  await page.goto('/');
  const rail = page.locator('aside.rail a[href^="/"]');
  const count = await rail.count();
  expect(count).toBe(8);
  for (let i = 0; i < count; i++) {
    const href = await rail.nth(i).getAttribute('href');
    const response = await page.request.get(href as string);
    expect(response.status(), `${href} answers`).toBe(200);
  }
});
