//! Bindings TypeScript : les types Rust exposés et un client typé des commandes,
//! écrits une fois pour tous les transports.

use std::fmt::Write as _;

use specta::Types;
use specta::datatype::DataType;
use specta_typescript::{Typescript, primitives};

use crate::command::Command;

const HEADER: &str = "// Fichier généré depuis les types Rust : ne pas modifier.\n// Régénérer avec `cargo xtask gen`.\n";

const CLIENT: &str = r#"
/** Appelle une commande du cœur ; un argument fonction reçoit les messages d'un flux. */
export type Invoke = (command: string, args: Record<string, unknown>) => Promise<unknown>;

/** Commandes typées du cœur, à travers le transport `invoke`. */
export const createCommands = (invoke: Invoke) => ({
"#;

/// Types et client de `commands` ; `types` contient les types hors commandes.
pub fn export(
    commands: &[Command],
    mut types: Types,
) -> Result<String, Box<dyn std::error::Error>> {
    let described: Vec<_> = commands
        .iter()
        .map(|command| {
            (
                command,
                (command.types.args)(&mut types),
                (command.types.result)(&mut types),
            )
        })
        .collect();
    let exporter = Typescript::default().header(HEADER);
    let mut out = exporter.export(&types, specta_serde::Format)?;
    let shown = |ty: &DataType| primitives::reference(&exporter, &types, ty);
    out.push_str(CLIENT);
    for (command, args, result) in described {
        match command.types.docs.lines().collect::<Vec<_>>().as_slice() {
            [] => {}
            [line] => writeln!(out, "\t/** {line} */")?,
            lines => writeln!(out, "\t/**\n\t * {}\n\t */", lines.join("\n\t * "))?,
        }
        let mut params = Vec::new();
        for arg in &args {
            let ty = shown(&arg.ty)?;
            params.push(if arg.channel {
                format!("{}: (message: {ty}) => void", arg.name)
            } else {
                format!("{}: {ty}", arg.name)
            });
        }
        let result = match &result {
            DataType::Tuple(tuple) if tuple.elements.is_empty() => if command.types.fallible {
                "null"
            } else {
                "void"
            }
            .to_owned(),
            result => shown(result)?,
        };
        let names: Vec<_> = args.iter().map(|arg| arg.name).collect();
        writeln!(
            out,
            "\t{}: ({}) => invoke(\"{}\", {{ {} }}) as Promise<{result}>,",
            camel(command.name),
            params.join(", "),
            command.name,
            names.join(", "),
        )?;
    }
    out.push_str("});\n");
    Ok(out)
}

fn camel(name: &str) -> String {
    let mut parts = name.split('_');
    let mut out = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let mut chars = part.chars();
        out.extend(chars.next().map(|c| c.to_ascii_uppercase()));
        out.push_str(chars.as_str());
    }
    out
}
