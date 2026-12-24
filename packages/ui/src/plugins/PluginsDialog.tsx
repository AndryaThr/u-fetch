import { useEffect, useState } from "react";
import type { PluginInfo, PluginOffer } from "../bindings";
import { useApp } from "../context";
import { Button } from "../ui/button";
import { Dialog, DialogActions } from "../ui/dialog";
import { ConfirmDialog, ErrorText } from "../ui/notice";
import { useTask } from "../ui/useTask";

/** `network:api.test` → la phrase qui dit ce que cela ouvre. */
function Permissions({ list }: { list: readonly string[] }) {
  const { t } = useApp().i18n;
  if (list.length === 0) return <p className="text-fg-muted">{t("plugins-no-access")}</p>;
  return (
    <ul className="list-disc pl-5">
      {list.map((permission) => {
        const at = permission.indexOf(":");
        return (
          <li key={permission} className="break-words">
            {t(`plugins-permission-${permission.slice(0, at)}`, {
              value: permission.slice(at + 1),
            })}
          </li>
        );
      })}
    </ul>
  );
}

/** Ce que demande un paquet, avant de l'installer. */
function Consent({
  offer,
  onAccept,
  onClose,
}: {
  offer: PluginOffer;
  onAccept(): void;
  onClose(): void;
}) {
  const { t } = useApp().i18n;
  const { name, version, replaces } = offer;
  return (
    <Dialog title={t("plugins-consent-title", { name })} onClose={onClose}>
      <p>
        {t(`plugins-kind-${offer.kind}`)} · {version}
        {replaces && ` · ${t("plugins-replaces", { version: replaces })}`}
      </p>
      {offer.permissions.length > 0 && <p>{t("plugins-asks")}</p>}
      <Permissions list={offer.permissions} />
      <p className="text-fg-muted">{t("plugins-trust")}</p>
      <DialogActions>
        <Button onClick={onClose}>{t("collection-cancel")}</Button>
        <Button variant="primary" onClick={onAccept}>
          {t(offer.permissions.length > 0 ? "plugins-grant" : "plugins-install")}
        </Button>
      </DialogActions>
    </Dialog>
  );
}

/** Plugins WebAssembly (plan 64) : installation, accès accordés, activation. */
export default function PluginsDialog({
  collectionId,
  onClose,
}: {
  collectionId: string;
  onClose(): void;
}) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  const { busy, error, setError, run } = useTask();
  const [plugins, setPlugins] = useState<PluginInfo[]>();
  const [offer, setOffer] = useState<PluginOffer>();
  const [removing, setRemoving] = useState<PluginInfo>();

  useEffect(() => {
    let live = true;
    transport.pluginsList(collectionId).then(
      (list) => live && setPlugins(list),
      (reason) => live && setError(reason),
    );
    return () => {
      live = false;
    };
  }, [transport, collectionId, setError]);

  const act = (action: () => Promise<PluginInfo[]>) =>
    void run(async () => setPlugins(await action()));
  const pick = (folder: boolean) =>
    void run(async () => setOffer((await transport.pluginPick(folder)) ?? undefined));

  if (offer) {
    return (
      <Consent
        offer={offer}
        onClose={() => setOffer(undefined)}
        onAccept={() => {
          setOffer(undefined);
          act(() => transport.pluginInstall(collectionId, offer.permissions));
        }}
      />
    );
  }
  if (removing) {
    return (
      <ConfirmDialog
        title={t("plugins-uninstall")}
        confirm={t("plugins-uninstall")}
        onClose={() => setRemoving(undefined)}
        onConfirm={() => act(() => transport.pluginUninstall(collectionId, removing.id))}
      >
        {t("plugins-uninstall-confirm", { name: removing.name })}
      </ConfirmDialog>
    );
  }
  return (
    <Dialog title={t("plugins-title")} className="w-[min(680px,94vw)]" onClose={onClose}>
      <p className="text-fg-muted">{t("plugins-intro")}</p>
      {plugins?.length === 0 && <p>{t("plugins-empty")}</p>}
      <ul aria-label={t("plugins-title")} className="flex min-h-0 flex-col gap-2 overflow-auto">
        {plugins?.map((plugin) => (
          <li
            key={plugin.id}
            aria-label={plugin.name}
            className="flex flex-col gap-2 rounded-md border border-border p-3"
          >
            <div className="flex items-start gap-2">
              <div className="min-w-0 flex-1">
                <h3 className="font-semibold break-words">{plugin.name}</h3>
                <p className="text-fg-muted">
                  {t(`plugins-kind-${plugin.kind}`)} · {plugin.version}
                </p>
              </div>
              <Button disabled={busy} onClick={() => setRemoving(plugin)}>
                {t("plugins-uninstall")}
              </Button>
            </div>
            {plugin.kind === "template-fn" && plugin.provides && (
              <p className="break-words">
                <code className="font-editor select-text">{`{{fn:${plugin.provides.name} …}}`}</code>{" "}
                {plugin.provides.description}
              </p>
            )}
            <Permissions list={plugin.permissions} />
            <div className="flex flex-wrap gap-4">
              <label className="flex items-center gap-2">
                <input
                  type="checkbox"
                  disabled={busy}
                  checked={plugin.enabled}
                  onChange={(e) => {
                    const { checked } = e.target;
                    act(() => transport.pluginEnable(collectionId, plugin.id, true, checked));
                  }}
                />
                {t("plugins-everywhere")}
              </label>
              {/* L'import ne se fait pas dans une collection. */}
              {plugin.kind !== "importer" && (
                <label className="flex items-center gap-2">
                  <input
                    type="checkbox"
                    disabled={busy}
                    checked={plugin.inCollection}
                    onChange={(e) => {
                      const { checked } = e.target;
                      act(() => transport.pluginEnable(collectionId, plugin.id, false, checked));
                    }}
                  />
                  {t("plugins-here")}
                </label>
              )}
            </div>
          </li>
        ))}
      </ul>
      <ErrorText error={error} />
      <DialogActions>
        <Button onClick={onClose}>{t("plugins-close")}</Button>
        <Button disabled={busy} onClick={() => pick(true)}>
          {t("plugins-from-folder")}
        </Button>
        <Button variant="primary" disabled={busy} onClick={() => pick(false)}>
          {t("plugins-from-file")}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
