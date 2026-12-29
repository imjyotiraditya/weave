//! The `#[component]` attribute.
//!
//! A component becomes a type with a method for each parameter. The type keeps
//! track of which required ones were given, and is a view once all of them are.

use proc_macro2::{Ident, TokenStream};
use quote::{format_ident, quote, quote_spanned};
use syn::spanned::Spanned;
use syn::{
    Attribute, Error, Expr, FnArg, GenericArgument, GenericParam, ItemFn, Pat, PathArguments,
    Result, Type, parse_quote,
};

struct Property {
    name: Ident,
    docs: Vec<Attribute>,
    ty: Type,
    kind: Kind,
}

enum Kind {
    /// Has to be given. The type parameter says whether it was.
    Required(Ident),
    /// As above, with a type that is only known by its traits.
    Generic(Ident, TokenStream),
    Optional(Expr),
    /// The views in braces.
    Children,
}

impl Property {
    fn new(argument: &mut FnArg, index: usize) -> Result<Self> {
        let FnArg::Typed(argument) = argument else {
            return Err(Error::new(argument.span(), "a component has no `self`"));
        };
        let Pat::Ident(name) = &*argument.pat else {
            return Err(Error::new(argument.pat.span(), "a property needs a name"));
        };
        let name = name.ident.clone();
        let mut default = None;
        let mut docs = Vec::new();
        for attribute in std::mem::take(&mut argument.attrs) {
            if attribute.path().is_ident("default") {
                default = Some(attribute.parse_args::<Expr>()?);
            } else if attribute.path().is_ident("doc") {
                docs.push(attribute);
            } else {
                argument.attrs.push(attribute);
            }
        }
        let ty = (*argument.ty).clone();
        let slot = format_ident!("P{index}");
        let kind = match (&ty, default) {
            (_, None) if name == "children" => Kind::Children,
            (Type::ImplTrait(bounds), None) => {
                let bounds = &bounds.bounds;
                Kind::Generic(slot, quote!(#bounds))
            }
            (Type::ImplTrait(_), Some(default)) => {
                let message = "a property with a default needs a type of its own";
                return Err(Error::new(default.span(), message));
            }
            (_, Some(default)) => Kind::Optional(default),
            (_, None) => Kind::Required(slot),
        };
        Ok(Self {
            name,
            docs,
            ty,
            kind,
        })
    }

    /// The type parameter of a property that has to be given.
    fn slot(&self) -> Option<&Ident> {
        match &self.kind {
            Kind::Required(slot) | Kind::Generic(slot, _) => Some(slot),
            Kind::Optional(_) | Kind::Children => None,
        }
    }

    /// What its method takes, and how that becomes the value.
    fn conversion(&self) -> (TokenStream, TokenStream) {
        let ty = &self.ty;
        let span = ty.span();
        match prop_value(ty) {
            Some(value) => (
                quote_spanned!(span=> impl ::whiplash::IntoProp<#value>),
                quote!(::whiplash::IntoProp::into_prop(value)),
            ),
            None => (
                quote_spanned!(span=> impl ::whiplash::component::IntoValue<#ty>),
                quote!(::whiplash::component::IntoValue::into_value(value)),
            ),
        }
    }
}

/// The `T` of a `Prop<T>`.
fn prop_value(ty: &Type) -> Option<&Type> {
    let Type::Path(path) = ty else {
        return None;
    };
    let last = path.path.segments.last()?;
    let PathArguments::AngleBracketed(arguments) = &last.arguments else {
        return None;
    };
    match arguments.args.first()? {
        GenericArgument::Type(value) if last.ident == "Prop" => Some(value),
        _ => None,
    }
}

pub fn expand(mut function: ItemFn) -> Result<TokenStream> {
    let visibility = function.vis.clone();
    let (docs, attributes) = std::mem::take(&mut function.attrs)
        .into_iter()
        .partition::<Vec<_>, _>(|a| a.path().is_ident("doc"));
    function.attrs = attributes;
    function.attrs.push(parse_quote!(#[allow(non_snake_case)]));
    function.vis = syn::Visibility::Inherited;

    let signature = &function.sig;
    if let Some(wrong) = signature.asyncness {
        return Err(Error::new(wrong.span(), "a component cannot be async"));
    }
    let mut generics = Vec::new();
    for parameter in &signature.generics.params {
        let GenericParam::Type(parameter) = parameter else {
            let message = "a component can only be generic over types";
            return Err(Error::new(parameter.span(), message));
        };
        generics.push(parameter.ident.clone());
    }
    let arguments = function.sig.inputs.iter_mut().enumerate();
    let properties = arguments.map(|(i, argument)| Property::new(argument, i));
    let properties = properties.collect::<Result<Vec<_>>>()?;

    let signature = &function.sig;
    let name = &signature.ident;
    let bounded = &signature.generics.params;
    let bounded = bounded.iter().map(|p| quote!(#p,)).collect::<TokenStream>();
    let filter = &signature.generics.where_clause;
    let slots = Vec::from_iter(properties.iter().filter_map(Property::slot));
    let names = Vec::from_iter(properties.iter().map(|p| &p.name));
    let missing = slots.iter().map(|_| quote!(::whiplash::component::Missing));

    let fields = properties
        .iter()
        .map(|Property { name, ty, kind, .. }| match kind {
            Kind::Required(slot) | Kind::Generic(slot, _) => quote!(#name: #slot),
            Kind::Optional(_) => quote!(#name: ::core::option::Option<#ty>),
            Kind::Children => quote!(#name: #ty),
        });
    let nothing = properties
        .iter()
        .map(|Property { name, kind, .. }| match kind {
            Kind::Required(_) | Kind::Generic(..) => quote!(#name: ::whiplash::component::Missing),
            Kind::Optional(_) => quote!(#name: ::core::option::Option::None),
            Kind::Children => quote!(#name: ::core::default::Default::default()),
        });
    let methods = properties.iter().map(|property| {
        let Property {
            name: field,
            docs,
            ty,
            kind,
        } = property;
        let (takes, value) = property.conversion();
        let (slot, bounds) = match kind {
            Kind::Children => return TokenStream::new(),
            Kind::Optional(_) => {
                return quote! {
                    impl<#bounded #(#slots),*> #name<#(#generics,)* #(#slots),*> #filter {
                        #(#docs)*
                        pub fn #field(mut self, value: #takes) -> Self {
                            self.#field = ::core::option::Option::Some(#value);
                            self
                        }
                    }
                };
            }
            Kind::Required(slot) => (slot, None),
            Kind::Generic(slot, bounds) => (slot, Some(bounds)),
        };
        let others = slots.iter().filter(|other| **other != slot);
        let before = slots.iter().map(|other| match *other == slot {
            true => quote!(::whiplash::component::Missing),
            false => quote!(#other),
        });
        let given = match bounds {
            Some(_) => quote!(#slot),
            None => quote!(#ty),
        };
        let after = slots.iter().map(|other| match *other == slot {
            true => quote!(::whiplash::component::Given<#given>),
            false => quote!(#other),
        });
        let rest = names.iter().filter(|other| **other != field);
        let (parameter, takes, value) = match bounds {
            Some(bounds) => (quote!(<#slot: #bounds>), quote!(#slot), quote!(value)),
            None => (TokenStream::new(), takes, value),
        };
        quote! {
            impl<#bounded #(#others),*> #name<#(#generics,)* #(#before),*> #filter {
                #(#docs)*
                pub fn #field #parameter(self, value: #takes) -> #name<#(#generics,)* #(#after),*> {
                    #name {
                        #field: ::whiplash::component::Given(#value),
                        #(#rest: self.#rest,)*
                        __changes: self.__changes,
                        __generics: self.__generics,
                    }
                }
            }
        }
    });
    let bounds = properties
        .iter()
        .filter_map(|property| match &property.kind {
            Kind::Generic(slot, bounds) => Some(quote!(#slot: #bounds)),
            _ => None,
        });
    let given = properties
        .iter()
        .filter_map(|Property { ty, kind, .. }| match kind {
            Kind::Required(_) => Some(quote!(::whiplash::component::Given<#ty>)),
            Kind::Generic(slot, _) => Some(quote!(::whiplash::component::Given<#slot>)),
            _ => None,
        });
    let values = properties
        .iter()
        .map(|Property { name, ty, kind, .. }| match kind {
            Kind::Required(_) | Kind::Generic(..) => quote!(self.#name.0),
            Kind::Optional(default) => {
                let convert = match prop_value(ty) {
                    Some(_) => quote!(::whiplash::IntoProp::into_prop),
                    None => quote!(::whiplash::component::IntoValue::into_value),
                };
                quote!(self.#name.unwrap_or_else(|| #convert(#default)))
            }
            Kind::Children => quote!(self.#name),
        });
    let children = properties
        .iter()
        .filter(|p| matches!(p.kind, Kind::Children));
    let container = children.map(|Property { name: field, .. }| {
        quote! {
            impl<#bounded #(#slots),*> ::whiplash::Container for #name<#(#generics,)* #(#slots),*> #filter {
                fn child(mut self, child: impl ::whiplash::View) -> Self {
                    self.#field = ::whiplash::Container::child(self.#field, child);
                    self
                }
            }
        }
    });

    Ok(quote! {
        #(#docs)*
        #visibility struct #name<#bounded #(#slots),*> #filter {
            #(#fields,)*
            __changes: ::whiplash::component::Changes,
            __generics: ::core::marker::PhantomData<fn() -> (#(#generics,)*)>,
        }

        impl<#bounded> ::core::default::Default for #name<#(#generics,)* #(#missing),*> #filter {
            fn default() -> Self {
                Self {
                    #(#nothing,)*
                    __changes: ::core::default::Default::default(),
                    __generics: ::core::marker::PhantomData,
                }
            }
        }

        #(#methods)*

        #(#container)*

        impl<#bounded #(#slots),*> ::whiplash::Styled for #name<#(#generics,)* #(#slots),*> #filter {
            fn change(mut self, change: impl ::core::ops::FnOnce(::whiplash::NodeId) + 'static) -> Self {
                self.__changes.push(change);
                self
            }
        }

        impl<#bounded #(#bounds),*> ::whiplash::View for #name<#(#generics,)* #(#given),*> #filter {
            fn node(self) -> ::whiplash::NodeId {
                #function
                self.__changes.apply(::whiplash::View::node(#name(#(#values),*)))
            }
        }
    })
}
