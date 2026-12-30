//! The `#[component]` attribute.
//!
//! A component becomes a type with a method for each parameter. The type keeps
//! track of which required ones were given, and is a view once all of them are.

use proc_macro2::{Ident, TokenStream};
use quote::{format_ident, quote, quote_spanned};
use syn::spanned::Spanned;
use syn::{
    Attribute, Error, Expr, FnArg, GenericArgument, GenericParam, ItemFn, Pat, PathArguments,
    Result, Type, Visibility, parse_quote,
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
        let convert = self.convert();
        let takes = if let Some(value) = prop_value(ty) {
            quote_spanned!(ty.span()=> impl ::whiplash::IntoProp<#value>)
        } else {
            quote_spanned!(ty.span()=> impl ::whiplash::component::IntoValue<#ty>)
        };
        (takes, quote!(#convert(value)))
    }

    /// The function that makes a value of its type.
    fn convert(&self) -> TokenStream {
        if prop_value(&self.ty).is_some() {
            quote!(::whiplash::IntoProp::into_prop)
        } else {
            quote!(::whiplash::component::IntoValue::into_value)
        }
    }

    /// Its field in the type of the component.
    fn field(&self) -> TokenStream {
        let Self { name, ty, kind, .. } = self;
        match kind {
            Kind::Required(slot) | Kind::Generic(slot, _) => quote!(#name: #slot),
            Kind::Optional(_) => quote!(#name: ::core::option::Option<#ty>),
            Kind::Children => quote!(#name: #ty),
        }
    }

    /// The field before the property is given.
    fn missing(&self) -> TokenStream {
        let name = &self.name;
        match self.kind {
            Kind::Required(_) | Kind::Generic(..) => quote!(#name: ::whiplash::component::Missing),
            Kind::Optional(_) => quote!(#name: ::core::option::Option::None),
            Kind::Children => quote!(#name: ::core::default::Default::default()),
        }
    }

    /// The type of the field once a required property is given.
    fn given(&self) -> Option<TokenStream> {
        let ty = &self.ty;
        match &self.kind {
            Kind::Required(_) => Some(quote!(::whiplash::component::Given<#ty>)),
            Kind::Generic(slot, _) => Some(quote!(::whiplash::component::Given<#slot>)),
            Kind::Optional(_) | Kind::Children => None,
        }
    }

    /// What the function gets for it.
    fn value(&self) -> TokenStream {
        let name = &self.name;
        match &self.kind {
            Kind::Required(_) | Kind::Generic(..) => quote!(self.#name.0),
            Kind::Optional(default) => {
                let convert = self.convert();
                quote!(self.#name.unwrap_or_else(|| #convert(#default)))
            }
            Kind::Children => quote!(self.#name),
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

struct Component {
    docs: Vec<Attribute>,
    visibility: Visibility,
    /// Builds the view, without what is part of the type.
    function: ItemFn,
    /// The type parameters of the function, without and with their bounds.
    generics: Vec<Ident>,
    bounded: TokenStream,
    properties: Vec<Property>,
}

pub fn expand(function: ItemFn) -> Result<TokenStream> {
    Component::new(function).map(|component| component.expand())
}

impl Component {
    fn new(mut function: ItemFn) -> Result<Self> {
        if let Some(wrong) = function.sig.asyncness {
            return Err(Error::new(wrong.span(), "a component cannot be async"));
        }
        let (docs, attributes) = std::mem::take(&mut function.attrs)
            .into_iter()
            .partition(|a| a.path().is_ident("doc"));
        function.attrs = attributes;
        function.attrs.push(parse_quote!(#[allow(non_snake_case)]));
        let visibility = std::mem::replace(&mut function.vis, Visibility::Inherited);

        let mut generics = Vec::new();
        let mut bounded = TokenStream::new();
        for parameter in &function.sig.generics.params {
            let GenericParam::Type(parameter) = parameter else {
                let message = "a component can only be generic over types";
                return Err(Error::new(parameter.span(), message));
            };
            generics.push(parameter.ident.clone());
            bounded.extend(quote!(#parameter,));
        }
        let arguments = function.sig.inputs.iter_mut().enumerate();
        let properties = arguments.map(|(i, argument)| Property::new(argument, i));
        let properties = properties.collect::<Result<_>>()?;
        Ok(Self {
            docs,
            visibility,
            function,
            generics,
            bounded,
            properties,
        })
    }

    /// The type parameters of all properties that have to be given.
    fn slots(&self) -> Vec<&Ident> {
        self.properties.iter().filter_map(Property::slot).collect()
    }

    /// The method that gives `property`, if it has one.
    fn method(&self, property: &Property) -> Option<TokenStream> {
        let Self {
            generics, bounded, ..
        } = self;
        let Property {
            name: field,
            docs,
            kind,
            ..
        } = property;
        let name = &self.function.sig.ident;
        let filter = &self.function.sig.generics.where_clause;
        let slots = self.slots();
        let (takes, value) = property.conversion();
        let (slot, parameter, takes, value) = match kind {
            Kind::Children => return None,
            Kind::Optional(_) => {
                return Some(quote! {
                    impl<#bounded #(#slots),*> #name<#(#generics,)* #(#slots),*> #filter {
                        #(#docs)*
                        pub fn #field(mut self, value: #takes) -> Self {
                            self.#field = ::core::option::Option::Some(#value);
                            self
                        }
                    }
                });
            }
            Kind::Required(slot) => (slot, None, takes, value),
            Kind::Generic(slot, bounds) => {
                let parameter = quote!(<#slot: #bounds>);
                (slot, Some(parameter), quote!(#slot), quote!(value))
            }
        };
        let others = slots.iter().filter(|&&other| other != slot);
        // The type parameters, with something else for this property.
        let with = |this: TokenStream| {
            let slots = slots.iter();
            Vec::from_iter(slots.map(|&other| {
                if other == slot {
                    this.clone()
                } else {
                    quote!(#other)
                }
            }))
        };
        let before = with(quote!(::whiplash::component::Missing));
        let given = property.given();
        let after = with(quote!(#given));
        let rest = self.properties.iter().map(|p| &p.name);
        let rest = rest.filter(|&other| other != field);
        Some(quote! {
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
        })
    }

    /// What takes the views in braces, if there is a property for them.
    fn container(&self) -> Option<TokenStream> {
        let Self {
            generics, bounded, ..
        } = self;
        let name = &self.function.sig.ident;
        let filter = &self.function.sig.generics.where_clause;
        let slots = self.slots();
        let mut properties = self.properties.iter();
        let field = &properties.find(|p| matches!(p.kind, Kind::Children))?.name;
        Some(quote! {
            impl<#bounded #(#slots),*> ::whiplash::Container for #name<#(#generics,)* #(#slots),*> #filter {
                fn child(mut self, child: impl ::whiplash::View) -> Self {
                    self.#field = ::whiplash::Container::child(self.#field, child);
                    self
                }
            }
        })
    }

    fn expand(&self) -> TokenStream {
        let Self {
            docs,
            visibility,
            function,
            generics,
            bounded,
            properties,
        } = self;
        let name = &function.sig.ident;
        let filter = &function.sig.generics.where_clause;
        let slots = self.slots();
        let nothing = slots.iter().map(|_| quote!(::whiplash::component::Missing));
        let fields = properties.iter().map(Property::field);
        let missing = properties.iter().map(Property::missing);
        let given = properties.iter().filter_map(Property::given);
        let values = properties.iter().map(Property::value);
        let bounds = properties
            .iter()
            .filter_map(|property| match &property.kind {
                Kind::Generic(slot, bounds) => Some(quote!(#slot: #bounds)),
                _ => None,
            });
        let methods = properties
            .iter()
            .filter_map(|property| self.method(property));
        let container = self.container();
        quote! {
            #(#docs)*
            #visibility struct #name<#bounded #(#slots),*> #filter {
                #(#fields,)*
                __changes: ::whiplash::component::Changes,
                __generics: ::core::marker::PhantomData<fn() -> (#(#generics,)*)>,
            }

            impl<#bounded> ::core::default::Default for #name<#(#generics,)* #(#nothing),*> #filter {
                fn default() -> Self {
                    Self {
                        #(#missing,)*
                        __changes: ::core::default::Default::default(),
                        __generics: ::core::marker::PhantomData,
                    }
                }
            }

            #(#methods)*

            #container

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
        }
    }
}
