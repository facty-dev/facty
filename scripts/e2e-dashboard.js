// The dashboard's end-to-end walk, driven through a real browser.
//
// Run it against a running server:
//
//   playwright-cli run-code --filename=scripts/e2e-dashboard.js
//
// It walks the surfaces a person actually uses, in the order a slice moves, and
// fails loudly: every step either finds the thing it is looking for or throws
// with what it saw instead. Server-rendered pages mean the assertions are about
// text and elements, not about a framework's internals.
//
// The base URL defaults to the local server; `E2E_BASE` overrides it, which is
// how the same script walks a seeded throwaway checkout on another port.
async (page) => {
  const base = typeof process !== 'undefined' && process.env.E2E_BASE ? process.env.E2E_BASE : 'http://127.0.0.1:8000';
  const seen = [];
  const fail = (where, said) => {
    throw new Error(`FAILED at ${where}: ${said}`);
  };
  const has = async (where, text) => {
    const body = await page.textContent('body');
    if (!body.includes(text)) fail(where, `expected to read "${text}"`);
    seen.push(where);
  };

  // 1. The front door answers "what needs me", and says so in words.
  await page.goto(`${base}/`);
  await has('queue', 'What needs you now');
  await has('queue', 'Verdicts waiting on you');
  await has('queue', 'Slices whose attempt stopped');
  await has('queue', 'Work to start');

  // 2. The strategy tree states the outcome and the problem this work serves.
  await page.goto(`${base}/strategy`);
  await has('strategy', 'The outcome');
  await has('strategy', 'stating the tree is data entry');

  // 3. The picture draws the same tree without a canvas.
  await page.goto(`${base}/strategy/map`);
  await has('map', 'The outcome');
  const nodes = await page.locator('.map .node').count();
  if (nodes < 1) fail('map', 'the tree drew no nodes');
  seen.push(`map:${nodes} nodes`);

  // 4. One slice: the three steps, the spec, and the form that ships.
  await page.goto(`${base}/strategy/slices/EXP-2`);
  await has('slice', 'What would show it worked');
  const steps = await page.locator('.steps .step').count();
  if (steps !== 3) fail('slice', `expected three steps, found ${steps}`);
  // The steps rail must mark something: the current step, or a finished one
  // once the slice has moved past it.
  await page.locator('.steps .step.current, .steps .step.done').first().waitFor({ timeout: 2000 });
  seen.push('slice:steps');
  await has('slice', 'a statement typed wrong can be corrected where it is shown');

  // 5. Once the loop has run, the page offers the verdict leg: judge the pull
  //    request, then merge what the gate judged. The button is present without
  //    a verdict, because judging is what creates one.
  const green = await page.locator('.steps .step.done').count();
  if (green >= 2) {
    await has('slice', 'Judge and merge');
    seen.push('slice:merge-offered');
  }

  // 5b. The verdict leg reports what the gate said, including when it refused.
  await page.goto(`${base}/reviews`);
  await has('reviews', 'Waiting on a person');
  await has('reviews', 'facty-dev/facty');

  // 6. The review list and the ontology page render, and the pack is signed.
  await page.goto(`${base}/reviews`);
  await has('reviews', 'Reviews');
  await page.goto(`${base}/ontology`);
  await has('ontology', 'ontology-facty-dev');

  // 6. The write path, on the checkout named by E2E_WRITE_BASE (a throwaway).
  //    Adding a problem is the edit every other edit sits under, and it proves
  //    the form, the CSRF token, the redirect and the flash all work together.
  const write = typeof process !== 'undefined' && process.env.E2E_WRITE_BASE ? process.env.E2E_WRITE_BASE : null;
  if (write) {
    const mark = `e2e marker ${Date.now()}`;
    await page.goto(`${write}/strategy`);
    await page.getByText('Add a problem').first().click();
    await page.fill('form[action="/strategy/problems"] input[name="statement"]', mark);
    await page.click('form[action="/strategy/problems"] button');
    await has('write', 'Added OPP-');          // the flash says what it added
    await page.goto(`${write}/strategy`);
    await has('write', mark);                   // and it survives a reload
    await page.goto(`${write}/strategy/map`);
    await has('write-map', mark);               // the picture reads the same tree
  }

  return { ok: true, walked: seen };
}
