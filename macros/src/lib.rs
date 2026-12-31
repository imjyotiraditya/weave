//! The macros of [ruthless](https://docs.rs/ruthless), which documents them.

mod component;
mod text;
mod view;

use proc_macro::TokenStream;
use syn::parse_macro_input;

#[proc_macro]
pub fn view(input: TokenStream) -> TokenStream {
    parse_macro_input!(input as view::Views).expand().into()
}

#[proc_macro_attribute]
pub fn component(arguments: TokenStream, item: TokenStream) -> TokenStream {
    let _nothing = parse_macro_input!(arguments as syn::parse::Nothing);
    let function = parse_macro_input!(item as syn::ItemFn);
    component::expand(function)
        .unwrap_or_else(|e| e.into_compile_error())
        .into()
}
