import { test, expect, Page } from '@playwright/test';

// The admin panel's happy paths: a person logs in, reads a list, creates a
// record, restates one, attaches evidence. Every write goes through the tree —
// the panel is a form over the tree's own operations, and a projection row
// follows it.

async function login(page: Page) {
  await page.goto('/admin');
  await expect(page).toHaveURL(/\/admin\/login$/);
  await page.getByLabel('Email address').fill(process.env.E2E_EMAIL || 'e2e@example.com');
  await page.getByLabel('Password', { exact: true }).fill(process.env.E2E_PASSWORD || 'e2e-password-123');
  await page.getByRole('button', { name: 'Log in' }).click();
  await expect(page).toHaveURL(/\/admin$/);
}

test('an anonymous visit goes to the login, and a person gets in', async ({ page }) => {
  await login(page);
  const body = page.locator('body');
  for (const resource of ['Goals', 'Opportunities', 'Solutions', 'Experiments', 'Evidences']) {
    await expect(body).toContainText(resource);
  }
  await expect(body).toContainText('E2E tester');
});

test('the panel lists the tree its projection was read from', async ({ page }) => {
  await login(page);
  await page.goto('/admin/opportunities');
  const body = page.locator('body');
  await expect(body).toContainText('OPP-1');
  await expect(body).toContainText('Key');
  await expect(body).toContainText('Statement');
  await expect(page.getByRole('link', { name: 'New opportunity' })).toBeVisible();
});

test('a new opportunity created through the form is in the tree', async ({ page }) => {
  await login(page);
  const statement = `Playwright asks a question (${Date.now()})`;
  await page.goto('/admin/opportunities/create');
  await page.getByLabel('Statement').fill(statement);
  await page.getByLabel('Status').fill('supported');
  await page.getByRole('button', { name: 'Create', exact: true }).click();

  await expect(page.locator('body')).toContainText(/created/i);
  await expect(page).toHaveURL(/\/admin\/opportunities\/\d+\/edit$/);
  await expect(page.getByLabel('Statement')).toHaveValue(statement);

  // And the list it was projected into reads it back: the list is paginated,
  // so the search finds the row rather than a page guess.
  await page.goto('/admin/opportunities');
  await page.getByPlaceholder('Search Key or Statement').fill(statement);
  await expect(page.locator('table')).toContainText(statement);
});

test('a restated node lands in the tree, and the row keeps its id', async ({ page }) => {
  await login(page);
  await page.goto('/admin/opportunities');
  const firstEdit = page.locator('a[href$="/edit"]').first();
  await expect(firstEdit).toBeVisible();
  await firstEdit.click();
  await expect(page).toHaveURL(/\/admin\/opportunities\/\d+\/edit$/);
  const before = page.url();

  const restated = `Restated by the Playwright happy path (${Date.now()})`;
  await page.getByLabel('Statement').fill(restated);
  await page.getByRole('button', { name: 'Save changes' }).click();

  await expect(page.locator('body')).toContainText(/saved/i);
  await expect(page).toHaveURL(before);
  await expect(page.getByLabel('Statement')).toHaveValue(restated);

  // A projection that moved the row would have answered "not found" here.
  await expect(page.locator('body')).not.toContainText('Not found');
});

test('evidence is attached to a node through the form', async ({ page }) => {
  await login(page);
  const reference = `https://example.com/e2e-${Date.now()}`;
  await page.goto('/admin/evidences/create');
  await page.getByLabel('Node').fill('OPP-1');
  await page.getByLabel('Kind').fill('link');
  await page.getByLabel('Reference').fill(reference);
  await page.getByLabel('Note').fill('the happy path attached this');
  await page.getByRole('button', { name: 'Create', exact: true }).click();

  await expect(page.locator('body')).toContainText(/created/i);
  await page.goto('/admin/evidences');
  await expect(page.locator('body')).toContainText(reference);
});

test('a bet is added to a problem, and a slice to the bet', async ({ page }) => {
  await login(page);

  const bet = `Playwright bet (${Date.now()})`;
  await page.goto('/admin/solutions/create');
  await page.getByLabel('Opportunity').fill('OPP-1');
  await page.getByLabel('Statement').fill(bet);
  await page.getByLabel('Bet').fill('the reviewer sees what changed');
  await page.getByRole('button', { name: 'Create', exact: true }).click();
  await expect(page.locator('body')).toContainText(/created/i);
  await expect(page).toHaveURL(/\/admin\/solutions\/\d+\/edit$/);
  await expect(page.getByLabel('Statement')).toHaveValue(bet);
  const solutionKey = (await page.locator('body').innerText()).match(/SOL-\d+/)?.[0];
  expect(solutionKey, 'the new bet has a key').toBeTruthy();

  const slice = `Playwright slice (${Date.now()})`;
  await page.goto('/admin/experiments/create');
  await page.getByLabel('Solution').fill(solutionKey as string);
  await page.getByLabel('Statement').fill(slice);
  await page.getByLabel('Journey').fill('open the page and see it');
  await page.getByLabel('Measure').fill('blocked verdicts');
  await page.getByRole('button', { name: 'Create', exact: true }).click();
  await expect(page.locator('body')).toContainText(/created/i);
  await expect(page).toHaveURL(/\/admin\/experiments\/\d+\/edit$/);
  await expect(page.getByLabel('Statement')).toHaveValue(slice);

  await page.goto('/admin/experiments');
  await page.getByPlaceholder('Search Key or Statement').fill(slice);
  await expect(page.locator('table')).toContainText(slice);
});
