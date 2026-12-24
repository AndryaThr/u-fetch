//! `ufetch plugins` avec les vrais plugins d'exemple (plan 64).

mod common;

use common::Cli;
use uf_testkit::example_plugins;

#[test]
fn a_plugin_is_granted_enabled_used_and_removed() {
    let Some(packages) = example_plugins() else {
        return;
    };
    let cli = Cli::new();
    let package = |folder: &str| packages.join(folder).to_str().unwrap().to_owned();

    // Refusé tant que l'accès n'est pas accordé ; la commande à taper est donnée.
    let auth = package("auth-demo");
    let refused = cli.run(&["plugins", "install", &auth]).expect(1);
    assert!(
        refused.err.contains("--grant env:UFETCH_EXAMPLE_KEY"),
        "{refused:?}"
    );
    cli.run(&["plugins", "list"]).expect(0);
    cli.run(&[
        "plugins",
        "install",
        &auth,
        "--grant",
        "env:UFETCH_EXAMPLE_KEY",
    ])
    .expect(0);

    for folder in ["exporter-demo", "importer-demo"] {
        cli.run(&["plugins", "install", &package(folder)]).expect(0);
    }
    cli.write("ufetch.yaml", "format: 1\nid: C1\nname: Boutique\n");
    cli.write("collection/_folder.yaml", "format: 1\nid: ROOT\n");
    cli.write(
        "collection/liste.req.yaml",
        "format: 1\nid: R1\nname: Liste\nmethod: GET\nurl: https://a.test/items\n",
    );
    let export = [
        "export",
        ".",
        "--format",
        "plugin:example-exporter",
        "--output",
        "out.ufp",
    ];
    let off = cli.run(&export).expect(1);
    assert!(off.err.contains("not active"), "{off:?}");
    cli.run(&["plugins", "enable", "example-exporter", "--collection", "."])
        .expect(0);
    assert!(cli.read("ufetch.yaml").contains("- example-exporter"));
    cli.run(&export).expect(0);
    assert!(
        cli.read("out.ufp")
            .contains("GET https://a.test/items | Liste")
    );

    // L'import n'a pas de collection : l'activation est globale.
    cli.run(&["convert", "out.ufp", "--output", "copie"])
        .expect(1);
    cli.run(&["plugins", "enable", "example-importer"])
        .expect(0);
    cli.run(&["convert", "out.ufp", "--output", "copie"])
        .expect(0);
    assert!(cli.read("copie/ufetch.yaml").contains("Boutique"));

    let list = cli
        .run(&[
            "plugins",
            "list",
            "--collection",
            ".",
            "--output-format",
            "json",
        ])
        .expect(0)
        .json();
    let state = |id: &str| {
        let row = list.as_array().unwrap().iter().find(|row| row["id"] == id);
        let row = row.unwrap();
        (row["enabled"].clone(), row["inCollection"].clone())
    };
    assert_eq!(state("example-exporter"), (false.into(), true.into()));
    assert_eq!(state("example-importer"), (true.into(), false.into()));
    assert_eq!(state("example-auth"), (false.into(), false.into()));

    cli.run(&["plugins", "remove", "example-auth"]).expect(0);
    let unknown = cli.run(&["plugins", "remove", "example-auth"]).expect(1);
    assert!(unknown.err.contains("not installed"), "{unknown:?}");
}
