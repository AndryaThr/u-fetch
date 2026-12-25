/** Site public : accueil, aide, téléchargements et documents légaux (`apps/docs`). */
export const SITE = "https://u-fetch.herilanto.com";

/** Page du site dans une langue : `siteUrl("fr", "downloads/")`. */
export const siteUrl = (language: string, page = "") =>
  `${SITE}/${language === "en" ? "" : `${language}/`}${page}`;
