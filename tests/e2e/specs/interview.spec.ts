import { test, expect } from '@playwright/test';

// The ontology interview's happy path: a slot is open, the screen asks for it,
// the answer is written into the document, and the next question follows.
//
// This runs against the second fixture (E2E_BASE_OPEN, default port 8092): an
// ontology with tests.framework and tests.assertion_tokens left out on purpose.

const open = process.env.E2E_BASE_OPEN || 'http://localhost:8092';

test('an open slot is asked, answered, and the document is written', async ({ page }) => {
  await page.goto(`${open}/interview/ontology`);
  const main = page.locator('main');
  await expect(main).toContainText('Ontology interview');
  await expect(main).toContainText('What command runs them?');

  // The question's own form: one value, one Answer button.
  await page.locator('input[name="value"]').fill('go test ./...');
  await page.locator('button[type="submit"]').click();
  await expect(page).toHaveURL(`${open}/interview/ontology`);

  // The next unstated slot follows the write, not a fixed script.
  await expect(page.locator('main')).toContainText('What does an assertion look like');
  await page.locator('input[name="value"]').fill('t.Errorf, t.Fatal');
  await page.locator('button[type="submit"]').click();

  await expect(page.locator('main').first()).toContainText(
    'Every slot this interview asks for is answered',
  );

  // And the document is what the subject was about: the ontology screen reads
  // the two answers back.
  await page.goto(`${open}/ontology`);
  const ontology = page.locator('main');
  await expect(ontology).toContainText('go test');
  await expect(ontology).toContainText('t.Errorf');
});
