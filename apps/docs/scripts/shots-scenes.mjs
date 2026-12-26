/** Une scène par capture ; les noms français passent par la table de `shots-names.mjs`. */
export default async ({ page, item, open, save, button, n }) => {
  const dialog = page.getByRole("dialog");
  await open("Temps réel");
  await item("WebSocket").click();
  await item("Téléscripteur").click();
  await button("realtime-connect").click();
  await page.waitForTimeout(4000);
  await save("realtime");

  await open("Catalogue de produits");
  await item("Produits").click();
  await item("Lister les produits").click();
  await button("request-send").click();
  await page.getByText("200 OK").waitFor();
  await save("request");

  await item("Boucles, branches et parallèle").click();
  await button("automation-start").click();
  await page.getByRole("cell", { name: /deux/ }).first().waitFor();
  await save("automation");

  await button("git-title").click();
  await dialog
    .getByText(/collection\/produits\/creer/)
    .first()
    .click();
  await dialog.getByText(/59\.9/).first().waitFor();
  await save("git");
  await page.keyboard.press("Escape");

  await button("load-title").click();
  await dialog
    .getByRole("combobox")
    .first()
    .selectOption({ label: n("Débit fixe") });
  await button("load-start").click();
  await dialog.getByText(/^p99/).first().waitFor();
  await button("load-start").waitFor({ timeout: 30_000 });
  await save("load");
  await page.keyboard.press("Escape");

  await page.keyboard.press("Control+,");
  await page.getByText("Tokyo Night").waitFor();
  await save("themes");
};
