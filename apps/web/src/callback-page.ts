import { handBack } from "./callback";
import { texts } from "./dialogs";

handBack();
document.body.textContent = texts().t("web-sign-in-done");
