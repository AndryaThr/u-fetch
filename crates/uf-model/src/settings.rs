//! Paramètres de l'application (plan 09), fichier `settings.yaml`.
//!
//! Tous les champs sont facultatifs : un fichier est une **couche** partielle,
//! fusionnée avec les autres par `uf-core::settings`. Les valeurs par défaut
//! vivent dans [`builtin`], pas dans le type.

use crate::collection::{KeyValue, McpMode};
use crate::protocol::LlmProvider;
use crate::{record, string_enum};

string_enum! {
    /// Langue de l'interface ; `system` : celle du système si elle est livrée.
    pub enum Language { System = "system", En = "en", Fr = "fr", Es = "es" }
}

string_enum! {
    /// Mode de couleurs (plan 10).
    pub enum ThemeMode { System = "system", Light = "light", Dark = "dark" }
}

string_enum! {
    pub enum Density { Compact = "compact", Comfortable = "comfortable" }
}

string_enum! {
    /// Au démarrage : rouvrir les dernières collections et onglets, ou rien.
    pub enum Startup { Restore = "restore", Empty = "empty" }
}

string_enum! {
    /// Où ouvrir une collection.
    pub enum OpenIn { CurrentWindow = "current-window", NewWindow = "new-window" }
}

string_enum! {
    pub enum TlsVersion { V1_0 = "1.0", V1_1 = "1.1", V1_2 = "1.2", V1_3 = "1.3" }
}

string_enum! {
    pub enum HttpVersion { Auto = "auto", V1_1 = "1.1", V2 = "2", V3 = "3" }
}

string_enum! {
    pub enum IpPreference { Auto = "auto", Ipv4 = "ipv4", Ipv6 = "ipv6" }
}

string_enum! {
    /// Vue de réponse ouverte par défaut (plan 17).
    pub enum ResponseView { Pretty = "pretty", Raw = "raw", Preview = "preview", Table = "table" }
}

string_enum! {
    /// Indentation d'une réponse mise en forme.
    pub enum ResponseIndent { Two = "spaces-2", Four = "spaces-4", Tab = "tab" }
}

string_enum! {
    pub enum PullMode { Merge = "merge", Rebase = "rebase" }
}

string_enum! {
    /// Dessin des zones et des contrôles (plan 78).
    pub enum DesignStyle { Flat = "flat", Card = "card", Soft = "soft", Outline = "outline", Sharp = "sharp" }
}

string_enum! {
    /// Méthodes HTTP : pastille pleine ou texte coloré.
    pub enum MethodStyle { Filled = "filled", Text = "text" }
}

record! {
    pub struct CollectionsSettings {
        /// Dossier proposé pour créer ou cloner une collection (`~` accepté).
        opt default_folder: Option<String> = "defaultFolder",
        opt open_in: Option<OpenIn> = "openIn",
    }
}

record! {
    /// Demander confirmation avant les actions destructrices.
    pub struct Confirmations {
        opt delete_item: Option<bool> = "deleteItem",
        /// Demander confirmation avant d'envoyer avec un environnement protégé.
        opt send_protected: Option<bool> = "sendProtected",
    }
}

record! {
    pub struct General {
        opt language: Option<Language> = "language",
        opt theme: Option<ThemeMode> = "theme",
        /// Schéma de couleurs ; ses versions claire et sombre suivent `theme`.
        opt color_scheme: Option<String> = "colorScheme",
        /// Remplace l'accent du schéma (`#rrggbb`).
        opt accent_color: Option<String> = "accentColor",
        opt style: Option<DesignStyle> = "style",
        /// Traits qui séparent les zones ; les champs gardent toujours leur contour.
        opt borders: Option<bool> = "borders",
        /// Arrondi, de 0 à 16 px ; absent : celui de `style`.
        opt radius: Option<u32> = "radius",
        /// Espace entre les zones, de 0 à 16 px ; absent : celui de `style`.
        opt gap: Option<u32> = "gap",
        opt method_style: Option<MethodStyle> = "methodStyle",
        opt density: Option<Density> = "density",
        opt startup: Option<Startup> = "startup",
        opt collections: Option<CollectionsSettings> = "collections",
        opt confirmations: Option<Confirmations> = "confirmations",
    }
}

record! {
    /// Police d'une zone de l'interface (plan 07).
    pub struct ZoneFont {
        opt family: Option<String> = "family",
        /// Pixels.
        opt size: Option<u32> = "size",
        opt line_height: Option<f64> = "lineHeight",
        opt weight: Option<u32> = "weight",
        opt ligatures: Option<bool> = "ligatures",
    }
}

record! {
    pub struct Fonts {
        opt ui: Option<ZoneFont> = "ui",
        opt editor: Option<ZoneFont> = "editor",
        opt output: Option<ZoneFont> = "output",
        opt console: Option<ZoneFont> = "console",
    }
}

record! {
    /// Résolution DNS forcée.
    pub struct DnsOverride {
        req host: String = "host",
        req address: String = "address",
    }
}

record! {
    /// Réglages par défaut des requêtes ; aussi la forme de `settings.requestDefaults`
    /// d'une collection, d'un dossier ou d'une requête.
    pub struct RequestDefaults {
        opt timeout_ms: Option<u64> = "timeoutMs",
        opt connect_timeout_ms: Option<u64> = "connectTimeoutMs",
        opt follow_redirects: Option<bool> = "followRedirects",
        opt max_redirects: Option<u32> = "maxRedirects",
        opt keep_method_on_redirect: Option<bool> = "keepMethodOnRedirect",
        opt auth_on_redirect: Option<bool> = "authOnRedirect",
        opt verify_tls: Option<bool> = "verifyTls",
        opt tls_min_version: Option<TlsVersion> = "tlsMinVersion",
        /// Liste de chiffrements au format OpenSSL ; absent : ceux de libcurl.
        opt tls_ciphers: Option<String> = "tlsCiphers",
        opt http_version: Option<HttpVersion> = "httpVersion",
        /// Passer en HTTP/3 si le serveur l'annonce (`Alt-Svc`), avec `httpVersion: auto`.
        opt use_alt_svc: Option<bool> = "useAltSvc",
        opt user_agent: Option<String> = "userAgent",
        #[schemars(default)]
        list default_headers: Vec<KeyValue> = "defaultHeaders",
        opt encode_url: Option<bool> = "encodeUrl",
        opt cookie_jar: Option<bool> = "cookieJar",
        /// Ne pas ajouter de `Referer` en suivant une redirection.
        opt remove_referer: Option<bool> = "removeReferer",
        opt decompress: Option<bool> = "decompress",
        /// `system`, `none` ou URL du proxy.
        opt proxy: Option<String> = "proxy",
        #[schemars(default)]
        list dns_overrides: Vec<DnsOverride> = "dnsOverrides",
        opt ip_preference: Option<IpPreference> = "ipPreference",
        /// Au-delà, le body de réponse est écrit sur disque (Mo).
        opt max_response_in_memory_mb: Option<u32> = "maxResponseInMemoryMb",
    }
}

record! {
    pub struct EditorSettings {
        opt tab_size: Option<u32> = "tabSize",
        opt insert_spaces: Option<bool> = "insertSpaces",
        opt word_wrap: Option<bool> = "wordWrap",
        opt vim_mode: Option<bool> = "vimMode",
        opt close_brackets: Option<bool> = "closeBrackets",
        opt format_json_on_paste: Option<bool> = "formatJsonOnPaste",
    }
}

record! {
    /// CA supplémentaire en plus du magasin système (plan 29).
    pub struct CaCertificate {
        req path: String = "path",
        #[schemars(default)]
        list hosts: Vec<String> = "hosts",
    }
}

record! {
    /// Certificat client PEM (cert + key) ou PKCS#12 (pfx).
    pub struct ClientCertificate {
        #[schemars(default)]
        list hosts: Vec<String> = "hosts",
        opt cert: Option<String> = "cert",
        opt key: Option<String> = "key",
        opt pfx: Option<String> = "pfx",
        opt passphrase_secret: Option<String> = "passphraseSecret",
        /// Valeur directe (tests, import) prioritaire sur le nom de secret.
        opt passphrase: Option<String> = "passphrase",
    }
}

record! {
    pub struct ProxyAuth {
        req username: String = "username",
        req password_secret: String = "passwordSecret",
        /// Valeur directe (tests, CLI) prioritaire sur le nom de secret.
        opt password: Option<String> = "password",
    }
}

record! {
    /// `system`, `none` ou `custom` avec URL, auth et exclusions (plan 29).
    pub struct ProxyConfig {
        req mode: String = "mode",
        opt url: Option<String> = "url",
        opt auth: Option<ProxyAuth> = "auth",
        #[schemars(default)]
        list exclude: Vec<String> = "exclude",
    }
}

record! {
    pub struct ResponseSettings {
        opt default_view: Option<ResponseView> = "defaultView",
        opt auto_format: Option<bool> = "autoFormat",
        opt indent: Option<ResponseIndent> = "indent",
        /// Clés des objets JSON dans l'ordre alphabétique.
        opt sort_keys: Option<bool> = "sortKeys",
        opt word_wrap: Option<bool> = "wordWrap",
        opt line_numbers: Option<bool> = "lineNumbers",
        /// Au-delà, le visualiseur virtuel est utilisé (Mo).
        opt virtual_threshold_mb: Option<u32> = "virtualThresholdMb",
        opt html_preview_scripts: Option<bool> = "htmlPreviewScripts",
        /// Taille annoncée ou reçue au-delà de laquelle la réception attend un accord ;
        /// 0 : jamais.
        opt warn_over_mb: Option<u32> = "warnOverMb",
        /// Sites dont l'aperçu charge toujours images, styles et polices.
        #[schemars(default)]
        list preview_sites: Vec<String> = "previewSites",
    }
}

record! {
    pub struct HistorySettings {
        opt retention_days: Option<u32> = "retentionDays",
        opt max_entries: Option<u32> = "maxEntries",
        opt save_bodies: Option<bool> = "saveBodies",
        opt save_secrets: Option<bool> = "saveSecrets",
        /// Dossier de la base d'historique ; absent : données locales de l'utilisateur.
        opt location: Option<String> = "location",
    }
}

record! {
    pub struct GitSettings {
        opt user_name: Option<String> = "userName",
        opt user_email: Option<String> = "userEmail",
        opt default_branch: Option<String> = "defaultBranch",
        opt pull_mode: Option<PullMode> = "pullMode",
        opt auto_fetch: Option<bool> = "autoFetch",
        /// Après un commit : pull, puis push (plan 68).
        opt sync_after_commit: Option<bool> = "syncAfterCommit",
        /// Scanner les fichiers indexés avant chaque commit (plan 38).
        opt scan_before_commit: Option<bool> = "scanBeforeCommit",
    }
}

record! {
    /// Scripts pre-request / post-response (plan 26).
    pub struct ScriptSettings {
        /// Durée maximale d'une exécution, en millisecondes.
        opt timeout_ms: Option<u64> = "timeoutMs",
        /// Mémoire maximale d'une exécution, en mégaoctets.
        opt memory_mb: Option<u32> = "memoryMb",
    }
}

record! {
    pub struct SecuritySettings {
        opt mask_secrets: Option<bool> = "maskSecrets",
    }
}

record! {
    /// Raccourci remappé : `keys` au format `Ctrl+Shift+K`, vide pour retirer.
    pub struct KeyBinding {
        req action: String = "action",
        req keys: String = "keys",
    }
}

record! {
    /// Serveur MCP de l'application (plan 52).
    pub struct McpServerSettings {
        opt enabled: Option<bool> = "enabled",
        /// Absent : ce que permet chaque collection.
        opt mode: Option<McpMode> = "mode",
        opt port: Option<u32> = "port",
    }
}

record! {
    /// Assistant IA local (plan 63) : désactivé par défaut, aucun appel sans
    /// configuration explicite. `keySecret` est le nom d'une variable secrète.
    pub struct AssistantSettings {
        #[schemars(extend("default" = false))]
        def(false) enabled: bool = "enabled",
        #[schemars(extend("default" = "ollama"))]
        def(LlmProvider::Ollama) provider: LlmProvider = "provider",
        opt url: Option<String> = "url",
        opt model: Option<String> = "model",
        opt key_secret: Option<String> = "keySecret",
        /// Nombre maximal d'allers-retours avec le modèle (garde-fou).
        #[schemars(extend("default" = 8))]
        def(8u32) max_steps: u32 = "maxSteps",
    }
}

record! {
    /// Contrôle des contrats de réponse (plan 54, `contracts`).
    pub struct ContractSettings {
        /// Faire échouer le test quand une réponse s'écarte de son contrat.
        opt fail_on_mismatch: Option<bool> = "failOnMismatch",
    }
}

record! {
    /// Proxy de capture (plan 61).
    pub struct CaptureProxySettings {
        opt port: Option<u32> = "port",
        /// Hôtes ni déchiffrés ni enregistrés ; `*` remplace n'importe quel texte.
        #[schemars(default)]
        list ignore_hosts: Vec<String> = "ignoreHosts",
        /// Au-delà, le body enregistré est coupé (le trafic, lui, passe entier).
        opt max_body_mb: Option<u32> = "maxBodyMb",
    }
}

record! {
    /// Fichier `settings.yaml` (une couche).
    pub struct AppSettings {
        opt general: Option<General> = "general",
        opt fonts: Option<Fonts> = "fonts",
        opt request_defaults: Option<RequestDefaults> = "requestDefaults",
        opt editor: Option<EditorSettings> = "editor",
        opt response: Option<ResponseSettings> = "response",
        opt history: Option<HistorySettings> = "history",
        opt git: Option<GitSettings> = "git",
        opt security: Option<SecuritySettings> = "security",
        opt scripts: Option<ScriptSettings> = "scripts",
        opt mcp_server: Option<McpServerSettings> = "mcpServer",
        opt assistant: Option<AssistantSettings> = "assistant",
        opt contracts: Option<ContractSettings> = "contracts",
        opt capture_proxy: Option<CaptureProxySettings> = "captureProxy",
        #[schemars(default)]
        list ca_certificates: Vec<CaCertificate> = "caCertificates",
        #[schemars(default)]
        list client_certificates: Vec<ClientCertificate> = "clientCertificates",
        opt proxy: Option<ProxyConfig> = "proxy",
        #[schemars(default)]
        list shortcuts: Vec<KeyBinding> = "shortcuts",
    }
}

record! {
    /// `ufetch.yaml > settings` : seulement ce qu'une collection partage (jamais l'apparence).
    pub struct CollectionSettings {
        opt request_defaults: Option<RequestDefaults> = "requestDefaults",
        #[schemars(default)]
        list ca_certificates: Vec<CaCertificate> = "caCertificates",
        #[schemars(default)]
        list client_certificates: Vec<ClientCertificate> = "clientCertificates",
        opt proxy: Option<ProxyConfig> = "proxy",
        opt contracts: Option<ContractSettings> = "contracts",
    }
}

/// Clés de premier niveau permises dans les couches de collection, dossier et requête.
pub const COLLECTION_KEYS: &[&str] = &[
    "requestDefaults",
    "caCertificates",
    "clientCertificates",
    "proxy",
    "contracts",
];

fn zone(family: &str, size: u32, line_height: f64, ligatures: bool) -> ZoneFont {
    ZoneFont {
        family: Some(family.to_owned()),
        size: Some(size),
        line_height: Some(line_height),
        weight: Some(400),
        ligatures: Some(ligatures),
        extra: Default::default(),
    }
}

/// Valeurs par défaut (couche `builtin`) : chaque paramètre a une valeur, sauf
/// ceux dont l'absence a un sens (`accentColor`, `radius`, `gap`, `history.location`, identité git).
pub fn builtin(version: &str) -> AppSettings {
    AppSettings {
        general: Some(General {
            language: Some(Language::System),
            theme: Some(ThemeMode::System),
            color_scheme: Some("u-fetch".into()),
            accent_color: None,
            style: Some(DesignStyle::Flat),
            borders: Some(true),
            radius: None,
            gap: None,
            method_style: Some(MethodStyle::Filled),
            density: Some(Density::Comfortable),
            startup: Some(Startup::Restore),
            collections: Some(CollectionsSettings {
                default_folder: Some("~/u-fetch/collections".into()),
                open_in: Some(OpenIn::CurrentWindow),
                extra: Default::default(),
            }),
            confirmations: Some(Confirmations {
                delete_item: Some(true),
                send_protected: Some(true),
                extra: Default::default(),
            }),
            extra: Default::default(),
        }),
        fonts: Some(Fonts {
            ui: Some(zone("Inter", 13, 1.4, true)),
            editor: Some(zone("JetBrains Mono", 13, 1.5, true)),
            output: Some(zone("IBM Plex Mono", 13, 1.5, false)),
            console: Some(zone("Cascadia Code", 12, 1.4, false)),
            extra: Default::default(),
        }),
        request_defaults: Some(RequestDefaults {
            timeout_ms: Some(30_000),
            connect_timeout_ms: Some(10_000),
            follow_redirects: Some(true),
            max_redirects: Some(10),
            keep_method_on_redirect: Some(false),
            auth_on_redirect: Some(false),
            verify_tls: Some(true),
            tls_min_version: Some(TlsVersion::V1_2),
            tls_ciphers: None,
            http_version: Some(HttpVersion::Auto),
            use_alt_svc: Some(false),
            user_agent: Some(format!("u-fetch/{version}")),
            default_headers: Vec::new(),
            encode_url: Some(true),
            cookie_jar: Some(true),
            remove_referer: Some(true),
            decompress: Some(true),
            proxy: Some("system".into()),
            dns_overrides: Vec::new(),
            ip_preference: Some(IpPreference::Auto),
            max_response_in_memory_mb: Some(1),
            extra: Default::default(),
        }),
        editor: Some(EditorSettings {
            tab_size: Some(2),
            insert_spaces: Some(true),
            word_wrap: Some(false),
            vim_mode: Some(false),
            close_brackets: Some(true),
            format_json_on_paste: Some(false),
            extra: Default::default(),
        }),
        response: Some(ResponseSettings {
            default_view: Some(ResponseView::Pretty),
            auto_format: Some(true),
            indent: Some(ResponseIndent::Two),
            sort_keys: Some(false),
            word_wrap: Some(false),
            line_numbers: Some(true),
            virtual_threshold_mb: Some(5),
            html_preview_scripts: Some(false),
            warn_over_mb: Some(100),
            preview_sites: Vec::new(),
            extra: Default::default(),
        }),
        history: Some(HistorySettings {
            retention_days: Some(30),
            max_entries: Some(10_000),
            save_bodies: Some(true),
            save_secrets: Some(false),
            location: None,
            extra: Default::default(),
        }),
        git: Some(GitSettings {
            user_name: None,
            user_email: None,
            default_branch: Some("main".into()),
            pull_mode: Some(PullMode::Merge),
            auto_fetch: Some(false),
            sync_after_commit: Some(false),
            scan_before_commit: Some(true),
            extra: Default::default(),
        }),
        security: Some(SecuritySettings {
            mask_secrets: Some(true),
            extra: Default::default(),
        }),
        scripts: Some(ScriptSettings {
            timeout_ms: Some(10_000),
            memory_mb: Some(64),
            extra: Default::default(),
        }),
        mcp_server: Some(McpServerSettings {
            enabled: Some(false),
            mode: None,
            port: Some(7341),
            extra: Default::default(),
        }),
        assistant: Some(AssistantSettings {
            enabled: false,
            provider: LlmProvider::Ollama,
            url: None,
            model: None,
            key_secret: None,
            max_steps: 8,
            extra: Default::default(),
        }),
        contracts: Some(ContractSettings {
            fail_on_mismatch: Some(false),
            extra: Default::default(),
        }),
        capture_proxy: Some(CaptureProxySettings {
            port: Some(8899),
            ignore_hosts: Vec::new(),
            max_body_mb: Some(4),
            extra: Default::default(),
        }),
        ca_certificates: Vec::new(),
        client_certificates: Vec::new(),
        proxy: None,
        shortcuts: Vec::new(),
        extra: Default::default(),
    }
}
