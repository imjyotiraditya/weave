//! The `view!` macro. Its syntax is documented where whiplash exports it.

use proc_macro2::{Ident, Span, TokenStream};
use quote::{ToTokens, quote, quote_spanned};
use syn::ext::IdentExt;
use syn::parse::{Parse, ParseStream};
use syn::spanned::Spanned;
use syn::{Expr, ExprLet, ExprLit, Lit, Pat, Path, Result, Token, braced, parenthesized, token};

use crate::text;

/// Views one after another.
pub struct Views(Vec<Item>);

enum Item {
    Element(Element),
    /// Any view, from an expression in parentheses.
    Expression(TokenStream),
    Let(syn::Stmt),
    If(If),
    For(For),
    Match(Match),
}

struct Element {
    name: Path,
    values: Vec<TokenStream>,
    properties: Vec<(Ident, TokenStream)>,
    children: Option<Views>,
}

struct If {
    condition: Expr,
    then: Views,
    otherwise: Option<Views>,
}

struct For {
    item: Pat,
    items: Expr,
    body: Views,
}

struct Match {
    value: Expr,
    arms: Vec<Arm>,
}

struct Arm {
    pattern: Pat,
    guard: Option<Expr>,
    body: Views,
}

fn in_braces(input: ParseStream<'_>) -> Result<Views> {
    let content;
    braced!(content in input);
    content.parse()
}

impl Parse for Views {
    fn parse(input: ParseStream<'_>) -> Result<Self> {
        let mut items = Vec::new();
        while !input.is_empty() {
            items.push(input.parse()?);
        }
        Ok(Self(items))
    }
}

impl Parse for Item {
    fn parse(input: ParseStream<'_>) -> Result<Self> {
        let next = input.lookahead1();
        if next.peek(token::Paren) {
            let content;
            parenthesized!(content in input);
            let tokens = content.parse::<Expr>()?.into_token_stream();
            if !content.is_empty() {
                return Err(content.error("only one expression can be here"));
            }
            Ok(Self::Expression(tokens))
        } else if next.peek(Token![let]) {
            input.parse().map(Self::Let)
        } else if next.peek(Token![if]) {
            input.parse().map(Self::If)
        } else if next.peek(Token![for]) {
            input.parse().map(Self::For)
        } else if next.peek(Token![match]) {
            input.parse().map(Self::Match)
        } else if next.peek(syn::Ident) || next.peek(Token![crate]) || next.peek(Token![::]) {
            input.parse().map(Self::Element)
        } else {
            Err(input.error("expected a view, `if`, `for`, `match`, `let` or `(expression)`"))
        }
    }
}

impl Parse for Element {
    fn parse(input: ParseStream<'_>) -> Result<Self> {
        let mut element = Self {
            name: input.call(Path::parse_mod_style)?,
            values: Vec::new(),
            properties: Vec::new(),
            children: None,
        };
        let has_arguments = input.peek(token::Paren);
        if has_arguments {
            let arguments;
            parenthesized!(arguments in input);
            while !arguments.is_empty() {
                element.parse_argument(&arguments)?;
                if !arguments.is_empty() {
                    arguments.parse::<Token![,]>()?;
                }
            }
        }
        if input.peek(token::Brace) {
            element.children = Some(in_braces(input)?);
        } else if !has_arguments {
            return Err(input.error("expected `(` with properties or `{` with children"));
        }
        Ok(element)
    }
}

impl Element {
    fn parse_argument(&mut self, input: ParseStream<'_>) -> Result<()> {
        let named =
            input.peek(syn::Ident::peek_any) && input.peek2(Token![:]) && !input.peek2(Token![::]);
        if named {
            let name = input.parse()?;
            input.parse::<Token![:]>()?;
            self.properties.push((name, argument(input)?));
        } else if self.properties.is_empty() {
            self.values.push(argument(input)?);
        } else {
            return Err(input.error("values without a name come before the named ones"));
        }
        Ok(())
    }
}

/// An expression, or text with values in it.
fn argument(input: ParseStream<'_>) -> Result<TokenStream> {
    let value: Expr = input.parse()?;
    if let Expr::Lit(ExprLit {
        lit: Lit::Str(literal),
        ..
    }) = &value
        && let Some(text) = text::expand(literal)?
    {
        return Ok(text);
    }
    Ok(value.into_token_stream())
}

impl Parse for If {
    fn parse(input: ParseStream<'_>) -> Result<Self> {
        input.parse::<Token![if]>()?;
        let condition = input.call(Expr::parse_without_eager_brace)?;
        let then = in_braces(input)?;
        let otherwise = if !input.peek(Token![else]) {
            None
        } else {
            input.parse::<Token![else]>()?;
            Some(if input.peek(Token![if]) {
                Views(vec![Item::If(input.parse()?)])
            } else {
                in_braces(input)?
            })
        };
        Ok(Self {
            condition,
            then,
            otherwise,
        })
    }
}

impl Parse for For {
    fn parse(input: ParseStream<'_>) -> Result<Self> {
        input.parse::<Token![for]>()?;
        let item = input.call(Pat::parse_multi_with_leading_vert)?;
        input.parse::<Token![in]>()?;
        Ok(Self {
            item,
            items: input.call(Expr::parse_without_eager_brace)?,
            body: in_braces(input)?,
        })
    }
}

impl Parse for Match {
    fn parse(input: ParseStream<'_>) -> Result<Self> {
        input.parse::<Token![match]>()?;
        let value = input.call(Expr::parse_without_eager_brace)?;
        let content;
        braced!(content in input);
        let mut arms = Vec::new();
        while !content.is_empty() {
            arms.push(content.parse()?);
        }
        Ok(Self { value, arms })
    }
}

impl Parse for Arm {
    fn parse(input: ParseStream<'_>) -> Result<Self> {
        let pattern = input.call(Pat::parse_multi_with_leading_vert)?;
        let guard = if input.peek(Token![if]) {
            input.parse::<Token![if]>()?;
            Some(input.parse()?)
        } else {
            None
        };
        input.parse::<Token![=>]>()?;
        let body = if input.peek(token::Brace) {
            in_braces(input)?
        } else {
            Views(vec![input.parse()?])
        };
        if input.peek(Token![,]) {
            input.parse::<Token![,]>()?;
        }
        Ok(Self {
            pattern,
            guard,
            body,
        })
    }
}

impl Views {
    pub fn expand(&self) -> TokenStream {
        let views = self.one_view();
        quote! {{
            #[allow(unused_imports)]
            use ::whiplash::{Container as _, Styled as _};
            #views
        }}
    }

    /// The only view, or a fragment with all of them.
    fn one_view(&self) -> TokenStream {
        match &self.0[..] {
            [Item::Let(_)] | [] => self.fragment(),
            [item] => item.expand(),
            _ => self.fragment(),
        }
    }

    fn fragment(&self) -> TokenStream {
        self.add_to(quote!(::whiplash::Fragment::default()), Span::call_site())
    }

    /// `span` is what errors point at if the parent takes no children.
    fn add_to(&self, parent: TokenStream, span: Span) -> TokenStream {
        // A name that the expressions in the view cannot see.
        let name = Ident::new("parent", Span::mixed_site());
        let steps = self.0.iter().map(|item| match item {
            Item::Let(statement) => statement.into_token_stream(),
            _ => {
                let child = item.expand();
                let add = quote_spanned!(span=> ::whiplash::Container::child);
                quote!(let #name = #add(#name, #child);)
            }
        });
        quote! {{
            let #name = #parent;
            #(#steps)*
            #name
        }}
    }
}

impl Item {
    fn expand(&self) -> TokenStream {
        match self {
            Self::Element(element) => element.expand(),
            Self::Expression(tokens) => tokens.clone(),
            Self::Let(statement) => statement.into_token_stream(),
            Self::If(choice) => choice.expand(),
            Self::For(For { item, items, body }) => {
                let body = body.one_view();
                quote!(::whiplash::For::new(move || #items, move |#item| #body))
            }
            Self::Match(Match { value, arms }) => {
                let arms = arms.iter().map(|arm| {
                    let Arm {
                        pattern,
                        guard,
                        body,
                    } = arm;
                    let guard = guard.iter();
                    // One type for all arms.
                    let body = body.fragment();
                    quote!(#pattern #(if #guard)* => #body)
                });
                one_of(value, quote!(#(#arms)*))
            }
        }
    }
}

/// A view chosen by a value, and built again whenever a signal it reads
/// changes.
fn one_of(value: &Expr, arms: TokenStream) -> TokenStream {
    let name = Ident::new("value", Span::mixed_site());
    quote! {
        ::whiplash::For::new(
            move || ::core::iter::once(#value),
            move |#name| match #name { #arms },
        )
    }
}

impl If {
    fn expand(&self) -> TokenStream {
        if let Expr::Let(ExprLet { pat, expr, .. }) = &self.condition {
            let then = self.then.fragment();
            let otherwise = match &self.otherwise {
                Some(views) => views.fragment(),
                None => quote!(::whiplash::Fragment::default()),
            };
            return one_of(expr, quote!(#pat => #then, _ => #otherwise,));
        }
        let condition = &self.condition;
        let then = self.then.one_view();
        let otherwise = match &self.otherwise {
            Some(views) => {
                let views = views.one_view();
                quote!(move || #views)
            }
            None => quote!(::whiplash::Fragment::default),
        };
        quote!(::whiplash::Show::new(move || #condition, move || #then, #otherwise))
    }
}

impl Element {
    fn expand(&self) -> TokenStream {
        let (name, values) = (&self.name, &self.values);
        let span = name.span();
        let new = if values.is_empty() {
            quote_spanned!(span=> #name::default())
        } else {
            quote_spanned!(span=> #name::new(#(#values),*))
        };
        let properties = self.properties.iter();
        let properties =
            properties.map(|(name, value)| quote_spanned!(name.span()=> .#name(#value)));
        let view = quote!(#new #(#properties)*);
        match &self.children {
            Some(children) => children.add_to(view, span),
            None => view,
        }
    }
}
