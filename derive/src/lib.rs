//! Derives a typed model alongside an existing wire message.

use proc_macro::TokenStream;
use quote::{format_ident, quote};
use syn::{parse_macro_input, Data, DeriveInput, Field, Fields, LitStr, Type};

#[proc_macro_derive(TypedMessage, attributes(g2h_typed))]
pub fn typed_message(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    expand(input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

fn expand(input: DeriveInput) -> syn::Result<proc_macro2::TokenStream> {
    let wire = &input.ident;
    let typed = format_ident!("{wire}Typed");
    let visibility = &input.vis;
    let Data::Struct(data) = &input.data else {
        return Err(syn::Error::new_spanned(
            wire,
            "expected a wire message struct",
        ));
    };
    let Fields::Named(fields) = &data.fields else {
        return Err(syn::Error::new_spanned(wire, "expected named fields"));
    };
    let mut declarations = Vec::new();
    let mut from_wire = Vec::new();
    let mut into_wire = Vec::new();

    for field in &fields.named {
        let name = &field.ident;
        let ty = &field.ty;
        let docs = field
            .attrs
            .iter()
            .filter(|attr| attr.path().is_ident("doc"));
        let visibility = &field.vis;
        if let Some(adapter) = Adapter::parse(field)? {
            let value_type = &adapter.value_type;
            let decode = &adapter.from_wire;
            let encode = &adapter.into_wire;
            let (typed_ty, serde, from, into) = match adapter.cardinality.as_str() {
                "optional" => (
                    quote!(::core::option::Option<#value_type>),
                    quote!(#[serde(skip_serializing_if = "Option::is_none")]),
                    quote!(wire.#name.map(#decode)),
                    quote!(typed.#name.map(#encode)),
                ),
                "repeated" => (
                    quote!(::std::vec::Vec<#value_type>),
                    quote!(#[serde(skip_serializing_if = "Vec::is_empty")]),
                    quote!(wire.#name.into_iter().map(#decode).collect()),
                    quote!(typed.#name.into_iter().map(#encode).collect()),
                ),
                "singular" => (
                    quote!(#value_type),
                    quote!(),
                    quote!(#decode(wire.#name)),
                    quote!(#encode(typed.#name)),
                ),
                _ => return Err(syn::Error::new_spanned(field, "unknown string cardinality")),
            };
            declarations.push(quote!(#(#docs)* #serde #visibility #name: #typed_ty));
            from_wire.push(quote!(#name: #from));
            into_wire.push(quote!(#name: #into));
        } else {
            let serde = field
                .attrs
                .iter()
                .filter(|attr| attr.path().is_ident("serde"));
            declarations.push(quote!(#(#docs)* #(#serde)* #visibility #name: #ty));
            from_wire.push(quote!(#name: wire.#name));
            into_wire.push(quote!(#name: typed.#name));
        }
    }

    let docs = input
        .attrs
        .iter()
        .filter(|attr| attr.path().is_ident("doc"));
    Ok(quote! {
        #(#docs)*
        #[derive(Clone, Debug, serde::Serialize)]
        #visibility struct #typed {
            #(#declarations,)*
        }

        impl From<#wire> for #typed {
            fn from(wire: #wire) -> Self {
                Self { #(#from_wire,)* }
            }
        }

        impl From<#typed> for #wire {
            fn from(typed: #typed) -> Self {
                Self { #(#into_wire,)* }
            }
        }
    })
}

struct Adapter {
    value_type: Type,
    from_wire: syn::ExprPath,
    into_wire: syn::ExprPath,
    cardinality: String,
}

impl Adapter {
    fn parse(field: &Field) -> syn::Result<Option<Self>> {
        let Some(attr) = field
            .attrs
            .iter()
            .find(|attr| attr.path().is_ident("g2h_typed"))
        else {
            return Ok(None);
        };
        let mut value_type = None;
        let mut from_wire = None;
        let mut into_wire = None;
        let mut cardinality = None;
        attr.parse_nested_meta(|meta| {
            let value = meta.value()?.parse::<LitStr>()?;
            if meta.path.is_ident("value_type") {
                value_type = Some(value.parse()?);
            } else if meta.path.is_ident("from_wire") {
                from_wire = Some(value.parse()?);
            } else if meta.path.is_ident("into_wire") {
                into_wire = Some(value.parse()?);
            } else if meta.path.is_ident("cardinality") {
                cardinality = Some(value.value());
            } else {
                return Err(meta.error("unknown typed field property"));
            }
            Ok(())
        })?;
        let missing = |name| syn::Error::new_spanned(attr, format!("missing {name}"));
        Ok(Some(Self {
            value_type: value_type.ok_or_else(|| missing("value_type"))?,
            from_wire: from_wire.ok_or_else(|| missing("from_wire"))?,
            into_wire: into_wire.ok_or_else(|| missing("into_wire"))?,
            cardinality: cardinality.ok_or_else(|| missing("cardinality"))?,
        }))
    }
}
