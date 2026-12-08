// Run against a fixture with /concept/ and /term/. Both have a Business &
// Management Audience and Ontology tab; the latter uses /model/ on /term/.
async page => {
  const root = new URL('./', page.url());
  const visit = path => new URL(path, root).href;
  const matches = path => url => url.href === visit(path);
  const expectSelected = async name => {
    const tab = page.getByRole('tab', {name, exact: true});
    if (await tab.getAttribute('aria-selected') !== 'true') {
      throw new Error(`Expected ${name} to be selected at ${page.url()}`);
    }
  };

  await page.goto(visit('concept/'));
  await page.waitForURL(matches('concept/business-and-management-audience/'));
  await expectSelected('Business & Management Audience');
  await page.getByRole('tab', {name: 'Ontology', exact: true}).click();
  await page.waitForURL(matches('concept/ontology/'));
  await expectSelected('Ontology');
  await page.getByRole('link', {name: 'Compare term', exact: true}).click();
  await page.waitForURL(matches('term/model/'));
  await expectSelected('Ontology');

  await page.reload();
  await expectSelected('Ontology');
  await page.goto(visit('term/business-and-management-audience/'));
  await expectSelected('Business & Management Audience');
  await page.goto(visit('concept/ontology/#ontology'));
  await page.waitForURL(matches('concept/ontology/'));
  await expectSelected('Ontology');
  await page.goto(visit('concept/#ontology'));
  await page.waitForURL(matches('concept/ontology/'));
  await expectSelected('Ontology');
}
