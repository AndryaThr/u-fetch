//! `#[command]` : rend une fonction appelable par son nom, avec des arguments
//! JSON, depuis n'importe quel hôte (Tauri, agent HTTP, WebAssembly).

use proc_macro::TokenStream;
use quote::quote;
use syn::{
    Expr, ExprLit, FnArg, GenericArgument, ItemFn, Lit, Meta, Pat, PathArguments, ReturnType, Type,
    parse_macro_input,
};

/// Laisse la fonction telle quelle et ajoute un module du même nom, dont
/// `command()` décrit la commande : nom, documentation, types et appel.
///
/// Un argument `App`, `State<'_, T>` ou `Channel<T>` est fourni par l'hôte ;
/// les autres viennent du JSON, sous leur nom en camelCase. Une fonction qui
/// rend un `Result` a `CoreError` pour erreur.
#[proc_macro_attribute]
pub fn command(_: TokenStream, item: TokenStream) -> TokenStream {
    let function = parse_macro_input!(item as ItemFn);
    expand(&function)
        .unwrap_or_else(|error| error.to_compile_error())
        .into()
}

fn expand(function: &ItemFn) -> syn::Result<proc_macro2::TokenStream> {
    let name = &function.sig.ident;
    let vis = &function.vis;
    let name_text = name.to_string();
    let docs = docs(function);
    let mut values = Vec::new();
    let mut args = Vec::new();
    for input in &function.sig.inputs {
        let FnArg::Typed(input) = input else {
            return Err(syn::Error::new_spanned(
                input,
                "une commande est une fonction libre",
            ));
        };
        let Pat::Ident(pat) = input.pat.as_ref() else {
            return Err(syn::Error::new_spanned(
                &input.pat,
                "un argument de commande a un nom",
            ));
        };
        let key = camel(&pat.ident.to_string());
        let ty = input.ty.as_ref();
        match last_segment(ty) {
            Some((ident, _)) if ident == "App" => values.push(quote!(app.clone())),
            Some((ident, _)) if ident == "State" => values.push(quote!(app.state())),
            Some((ident, Some(message))) if ident == "Channel" => {
                values.push(quote!(args.channel(#key)?));
                args.push(quote!(::uf_app::command::Arg::channel::<#message>(#key, types)));
            }
            _ => {
                values.push(quote!(args.value(#key)?));
                args.push(quote!(::uf_app::command::Arg::value::<#ty>(#key, types)));
            }
        }
    }
    let (result, fallible) = match &function.sig.output {
        ReturnType::Default => (quote!(()), false),
        ReturnType::Type(_, ty) => match last_segment(ty) {
            Some((ident, Some(ok))) if ident == "Result" => (quote!(#ok), true),
            _ => (quote!(#ty), false),
        },
    };
    let call = quote!(super::#name(#(#values),*));
    // Une commande synchrone peut lire le disque : elle ne tient pas le fil de l'hôte.
    let call = match (function.sig.asyncness.is_some(), fallible) {
        (true, true) => quote!(#call.await?),
        (true, false) => quote!(#call.await),
        (false, true) => quote!(::uf_app::command::blocking(move || #call).await?),
        (false, false) => quote!(::uf_app::command::blocking(move || Ok(#call)).await?),
    };
    Ok(quote! {
        #function

        #[doc(hidden)]
        #[allow(unused_imports, unused_mut, unused_variables)]
        #vis mod #name {
            use super::*;

            pub fn command() -> ::uf_app::command::Command {
                ::uf_app::command::Command {
                    name: #name_text,
                    #[cfg(not(target_os = "wasi"))]
                    types: ::uf_app::command::Signature {
                        docs: #docs,
                        args: |types| vec![#(#args),*],
                        result: <#result as ::uf_app::command::Type>::definition,
                        fallible: #fallible,
                    },
                    run: |app, mut args: ::uf_app::command::Args| ::std::boxed::Box::pin(async move {
                        ::uf_app::command::reply(&#call)
                    }),
                }
            }
        }
    })
}

/// Nom du dernier segment d'un type et son premier paramètre de type.
fn last_segment(ty: &Type) -> Option<(String, Option<&Type>)> {
    let Type::Path(path) = ty else { return None };
    let segment = path.path.segments.last()?;
    let first = match &segment.arguments {
        PathArguments::AngleBracketed(arguments) => {
            arguments.args.iter().find_map(|argument| match argument {
                GenericArgument::Type(ty) => Some(ty),
                _ => None,
            })
        }
        _ => None,
    };
    Some((segment.ident.to_string(), first))
}

fn docs(function: &ItemFn) -> String {
    let lines: Vec<String> = function
        .attrs
        .iter()
        .filter(|attribute| attribute.path().is_ident("doc"))
        .filter_map(|attribute| match &attribute.meta {
            Meta::NameValue(meta) => match &meta.value {
                Expr::Lit(ExprLit {
                    lit: Lit::Str(text),
                    ..
                }) => Some(text.value().trim().to_owned()),
                _ => None,
            },
            _ => None,
        })
        .collect();
    lines.join("\n")
}

fn camel(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut upper = false;
    for c in name.trim_start_matches('_').chars() {
        if c == '_' {
            upper = true;
        } else if upper {
            out.extend(c.to_uppercase());
            upper = false;
        } else {
            out.push(c);
        }
    }
    out
}
